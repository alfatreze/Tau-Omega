//! Pure portable domain core for Tau Omega (`native` + `wasm32-wasip1`, `D-023`, `D-027`).
//!
//! Contains zero UI code, zero network clients, and zero direct card-writing locks.

pub mod bound_artifacts;
pub mod device;
pub mod durability;
pub mod filter_1g1r;
pub mod identity;
pub mod library_source;
pub mod offline_intent;
pub mod patch;
pub mod platforms;
pub mod plugin;
pub mod policy;
pub mod save_sync;
pub mod staging;
pub mod target_pack;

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
        crate::filter_1g1r::OneG1RPolicy::export_all().unwrap();
        crate::filter_1g1r::OneG1RResult::export_all().unwrap();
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
        crate::save_sync::SaveFormat::export_all().unwrap();
        crate::save_sync::SaveSyncState::export_all().unwrap();
        crate::save_sync::SaveSyncDirection::export_all().unwrap();
        crate::save_sync::SaveSyncPlan::export_all().unwrap();
        crate::save_sync::SaveSyncBaseline::export_all().unwrap();
        crate::target_pack::TargetTopology::export_all().unwrap();
        crate::target_pack::TargetTransport::export_all().unwrap();
        crate::target_pack::SafetySeverity::export_all().unwrap();
        crate::target_pack::SafetyWhen::export_all().unwrap();
        crate::target_pack::FirmwareMethodV2::export_all().unwrap();
        crate::target_pack::SavePaddingMode::export_all().unwrap();
        crate::target_pack::SaveLocationMode::export_all().unwrap();
        crate::target_pack::BoxartFormat::export_all().unwrap();
        crate::target_pack::BoxartNaming::export_all().unwrap();
        crate::target_pack::PackKind::export_all().unwrap();
        crate::target_pack::DetectionConfidence::export_all().unwrap();
        crate::target_pack::CardLayoutMode::export_all().unwrap();
        crate::target_pack::HardwareRevision::export_all().unwrap();
        crate::target_pack::SafetyNotice::export_all().unwrap();
        crate::target_pack::FirmwareSpec::export_all().unwrap();
        crate::target_pack::BootShimOverride::export_all().unwrap();
        crate::target_pack::HardwarePackManifest::export_all().unwrap();
        crate::target_pack::SaveAdapterSpec::export_all().unwrap();
        crate::target_pack::BoxartSpec::export_all().unwrap();
        crate::target_pack::RequiredUserBlob::export_all().unwrap();
        crate::target_pack::ProvisionOp::export_all().unwrap();
        crate::target_pack::StackPackManifest::export_all().unwrap();
        crate::target_pack::PackCatalogEntry::export_all().unwrap();
        crate::target_pack::InstalledPackRecord::export_all().unwrap();
        crate::target_pack::DetectionCandidate::export_all().unwrap();
        crate::target_pack::CardBindingRecord::export_all().unwrap();
        crate::target_pack::CardDetectionResult::export_all().unwrap();
        crate::target_pack::TargetLoaderFileStatus::export_all().unwrap();
        crate::target_pack::TargetCardInspect::export_all().unwrap();
        crate::target_pack::BlankCardPrepPlan::export_all().unwrap();
        crate::offline_intent::IntentOpKind::export_all().unwrap();
        crate::offline_intent::IntentStatus::export_all().unwrap();
        crate::offline_intent::OfflineIntentRecord::export_all().unwrap();
        crate::offline_intent::ObservedCardFile::export_all().unwrap();
        crate::offline_intent::ObservedHostFile::export_all().unwrap();
        crate::offline_intent::ReconcileVerdict::export_all().unwrap();
        crate::offline_intent::ReconcileItem::export_all().unwrap();
        crate::offline_intent::ReconcilePlan::export_all().unwrap();
        crate::offline_intent::ReconcileExecuteReport::export_all().unwrap();
    }
}
