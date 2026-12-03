//! Automated Library Vault enrichment configuration & progress contracts (`D-027`, `D-030`).

/// Persistent user configuration for automated vault enrichers.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct EnricherConfig {
    pub run_after_scan: bool,
    pub run_after_import: bool,
    pub extract_headers: bool,
    pub compute_hashes: bool,
    pub lookup_hasheous: bool,
    pub auto_link_high_confidence_mods: bool,
    pub prefetch_artwork: bool,
}

impl Default for EnricherConfig {
    fn default() -> Self {
        Self {
            run_after_scan: true,
            run_after_import: true,
            extract_headers: true,
            compute_hashes: false,
            lookup_hasheous: false,
            auto_link_high_confidence_mods: true,
            prefetch_artwork: false,
        }
    }
}

/// The user's permission to send file fingerprints to an online service (D-037). Anything that sends them takes one,
/// and it can only be had from a configuration the user turned on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HashLookupConsent(());

impl EnricherConfig {
    pub fn hash_lookup_consent(&self) -> Option<HashLookupConsent> {
        self.lookup_hasheous.then_some(HashLookupConsent(()))
    }
}

/// Live streaming progress payload emitted during `vault_run_enrichers`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct EnricherProgress {
    pub job_id: String,
    pub source_id: String,
    pub stage: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub items_done: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub items_total: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub headers_enriched: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub hashes_enriched: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub mods_linked: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub artwork_fetched: u64,
    pub current_item: Option<String>,
}

/// Summary report returned when an enrichment pass completes or is cancelled.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct EnricherReport {
    pub source_id: String,
    pub headers_enriched: usize,
    pub platforms_recognized: usize,
    pub hashes_computed: usize,
    pub hasheous_matched: usize,
    pub mods_linked: usize,
    pub artwork_fetched: usize,
    pub cancelled: bool,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub elapsed_ms: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fingerprints_are_not_sent_until_the_user_turns_it_on() {
        let mut config = EnricherConfig::default();
        assert!(config.hash_lookup_consent().is_none());
        config.lookup_hasheous = true;
        assert!(config.hash_lookup_consent().is_some());
    }
}
