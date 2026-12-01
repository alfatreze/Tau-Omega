//! Multi-provider metadata waterfall & field lock resolution (`M3 · v0.9`, `D-030`).

use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MetadataCandidate {
    pub provider_id: String,
    pub field_name: String,
    pub value_json: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MetadataLockRecord {
    pub item_key: String,
    pub field_name: String,
    pub provider_id: String,
    pub locked: bool,
    pub value_json: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ResolvedMetadataField {
    pub field_name: String,
    pub value_json: String,
    pub provider_id: String,
    pub locked: bool,
}

/// Resolves metadata fields in `provider_priority` order while preserving explicit user locks.
pub fn merge_metadata_waterfall(
    provider_priority: &[&str],
    candidates: &[MetadataCandidate],
    locks: &[MetadataLockRecord],
) -> Vec<ResolvedMetadataField> {
    let mut resolved: BTreeMap<String, ResolvedMetadataField> = BTreeMap::new();
    let mut best_rank: BTreeMap<String, usize> = BTreeMap::new();

    for lock in locks {
        if lock.locked {
            resolved.insert(
                lock.field_name.clone(),
                ResolvedMetadataField {
                    field_name: lock.field_name.clone(),
                    value_json: lock.value_json.clone(),
                    provider_id: lock.provider_id.clone(),
                    locked: true,
                },
            );
        }
    }

    for cand in candidates {
        if resolved
            .get(&cand.field_name)
            .is_some_and(|existing| existing.locked)
        {
            continue;
        }
        let rank = provider_priority
            .iter()
            .position(|p| *p == cand.provider_id)
            .unwrap_or(usize::MAX);
        let current_rank = best_rank
            .get(&cand.field_name)
            .copied()
            .unwrap_or(usize::MAX);
        if !resolved.contains_key(&cand.field_name) || rank < current_rank {
            best_rank.insert(cand.field_name.clone(), rank);
            resolved.insert(
                cand.field_name.clone(),
                ResolvedMetadataField {
                    field_name: cand.field_name.clone(),
                    value_json: cand.value_json.clone(),
                    provider_id: cand.provider_id.clone(),
                    locked: false,
                },
            );
        }
    }

    resolved.into_values().collect()
}
