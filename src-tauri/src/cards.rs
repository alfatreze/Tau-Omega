//! Which card is this (D-046). A card is known by its volume, not by where it is mounted: two cards called "Pocket"
//! are two cards, and one card stays the same when it is mounted as "Pocket 1". The paths that Stable reads
//! (`card_bindings`, `offline_intents.card_key`) are still written.

use crate::{ErrorCode, TauError, host_cmds::HostState};
use std::{
    fs,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};
use tau_core::ledger_host;
use tau_engine::{offline_intent::CardSeen, target_pack::CardBindingRecord};
use tau_host::store::{CardQuery, CardRecord};

fn io(e: impl ToString) -> TauError {
    TauError {
        code: ErrorCode::Io,
        message: e.to_string(),
    }
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// Where a card is mounted, in one spelling.
pub fn canonical_path(card: &str) -> String {
    let trimmed = card.trim().trim_end_matches(['/', '\\']);
    if trimmed.is_empty() {
        return String::new();
    }
    fs::canonicalize(trimmed)
        .unwrap_or_else(|_| Path::new(trimmed).to_path_buf())
        .to_string_lossy()
        .into_owned()
}

pub fn label_for(card: &str) -> String {
    Path::new(card)
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| card.to_string())
}

/// The connected card's name for good, or one that holds while it stays connected.
fn id_of(path: &str) -> String {
    let root = Path::new(path);
    ledger_host::card_key(root).unwrap_or_else(|| ledger_host::passing_card_key(root))
}

pub fn seen(card: &CardRecord) -> CardSeen<'_> {
    CardSeen {
        id: &card.id,
        key: &card.path,
        first_seen: card.first_seen,
        declined_at: card.declined_at,
    }
}

/// The card connected at a path, remembered from now on. What the user said it is for comes along, and is put where the
/// path-based lookups find it.
pub fn connected(state: &HostState, card: &str) -> Result<CardRecord, TauError> {
    let path = canonical_path(card);
    if path.is_empty() || !Path::new(&path).is_dir() {
        return Err(TauError {
            code: ErrorCode::InvalidPathReference,
            message: "The card is not connected.".into(),
        });
    }
    let id = id_of(&path);
    connected_as(state, path, id)
}

pub(crate) fn connected_as(state: &HostState, path: String, id: String) -> Result<CardRecord, TauError> {
    let store = &state.store;
    let at_path = store.get_card_binding(&path).map_err(io)?;
    let now = unix_now();
    if ledger_host::is_passing(&id) {
        return Ok(CardRecord {
            label: at_path.as_ref().map_or_else(|| label_for(&path), |b| b.card_label.clone()),
            id,
            path,
            binding: at_path,
            // Nothing is known about it from before, so every change waiting here may be for it.
            first_seen: i64::MAX,
            last_seen: now,
            declined_at: 0,
        });
    }
    let others = store
        .cards(CardQuery::Path(&path))
        .map_err(io)?
        .iter()
        .any(|c| c.id != id);
    let known = store.cards(CardQuery::Id(&id)).map_err(io)?.pop();
    let own = known.as_ref().and_then(|c| c.binding.clone());
    // What was said about this path counts for this card only when no other card has been here.
    let binding = match (own, at_path.clone().filter(|_| !others)) {
        (Some(own), Some(path)) if path.confirmed_at > own.confirmed_at => Some(path),
        (None, path) => path,
        (own, _) => own,
    }
    .map(|b| CardBindingRecord {
        card_key: path.clone(),
        ..b
    });
    if let Some(binding) = &binding
        && at_path.as_ref() != Some(binding)
    {
        store.upsert_card_binding(binding).map_err(io)?;
    }
    let card = CardRecord {
        label: binding
            .as_ref()
            .map_or_else(|| label_for(&path), |b| b.card_label.clone()),
        id,
        path,
        binding,
        first_seen: known.as_ref().map_or(now, |c| c.first_seen),
        last_seen: now,
        declined_at: known.as_ref().map_or(0, |c| c.declined_at),
    };
    store.card_save(&card).map_err(io)?;
    Ok(card)
}

/// Keeps what the user said the card is for, by card and, for Stable, by path.
pub fn bind(state: &HostState, card: &CardRecord, binding: &CardBindingRecord) -> Result<(), TauError> {
    state.store.upsert_card_binding(binding).map_err(io)?;
    if ledger_host::is_passing(&card.id) {
        return Ok(());
    }
    state
        .store
        .card_save(&CardRecord {
            label: binding.card_label.clone(),
            binding: Some(binding.clone()),
            ..card.clone()
        })
        .map_err(io)
}

/// The user said that what is waiting here is for another card, so it is not asked about again. A card that cannot be
/// named is asked about again when it is next looked at.
pub fn declined(state: &HostState, card: &CardRecord) -> Result<(), TauError> {
    if ledger_host::is_passing(&card.id) {
        return Ok(());
    }
    let answered = CardRecord {
        declined_at: unix_now(),
        ..card.clone()
    };
    state.store.card_save(&answered).map_err(io)
}

/// The card a change chosen now is meant for: the one connected there, else the only one ever seen there.
pub fn intended(state: &HostState, card: &str) -> Result<Option<String>, TauError> {
    let path = canonical_path(card);
    if Path::new(&path).is_dir() {
        return connected(state, &path).map(|c| Some(c.id));
    }
    let known = state.store.cards(CardQuery::Path(&path)).map_err(io)?;
    Ok(match known.as_slice() {
        [only] => Some(only.id.clone()),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tau_engine::{
        offline_intent::{IntentOpKind, IntentStatus, OfflineIntentRecord, meant_for},
        target_pack::CardLayoutMode,
    };
    use tau_host::HostStore;

    const PATH: &str = "/Volumes/POCKET-of-a-test";

    fn state() -> HostState {
        HostState::new(HostStore::open_in_memory().unwrap())
    }

    fn see(state: &HostState, path: &str, id: &str) -> CardRecord {
        connected_as(state, path.into(), id.into()).unwrap()
    }

    fn binding(path: &str, hardware: &str, at: i64) -> CardBindingRecord {
        CardBindingRecord {
            card_key: path.into(),
            card_label: "Pocket".into(),
            hardware_id: hardware.into(),
            revision_id: None,
            stack_id: None,
            layout_mode: CardLayoutMode::KeepExisting,
            confirmed_at: at,
        }
    }

    fn wait(state: &HostState, id: &str, card_id: Option<&str>, created_at: i64) {
        state
            .store
            .upsert_offline_intent(&OfflineIntentRecord {
                id: id.into(),
                card_key: PATH.into(),
                card_label: "Pocket".into(),
                target_id: "analogue_pocket".into(),
                op_kind: IntentOpKind::CopyToCard,
                title: id.into(),
                source_path: None,
                dest_rel_path: "Assets/gb/common/a.gb".into(),
                expected_source_sha256: None,
                expected_card_sha256: None,
                patch_spec: None,
                status: IntentStatus::Queued,
                created_at,
                updated_at: created_at,
                card_id: card_id.map(Into::into),
            })
            .unwrap();
    }

    /// Titles of the changes for the card, and of those to ask about.
    fn waiting(state: &HostState, card: &CardRecord) -> (Vec<String>, Vec<String>) {
        let queued = state.store.list_offline_intents(None, Some(IntentStatus::Queued)).unwrap();
        let (mine, unsure) = meant_for(&seen(card), queued);
        let names = |list: Vec<OfflineIntentRecord>| list.into_iter().map(|i| i.id).collect();
        (names(mine), names(unsure))
    }

    #[test]
    fn two_cards_of_one_name_keep_their_own_device_and_changes() {
        let state = state();
        state.store.upsert_card_binding(&binding(PATH, "analogue_pocket", 5)).unwrap();
        let first = see(&state, PATH, "one");
        assert_eq!(first.binding.as_ref().unwrap().hardware_id, "analogue_pocket", "known from before the update");
        assert_eq!(intended(&state, PATH).unwrap().as_deref(), Some("one"));

        let second = see(&state, PATH, "two");
        assert!(second.binding.is_none(), "another card is asked about anew");
        bind(&state, &second, &binding(PATH, "game_bub", 9)).unwrap();
        assert_eq!(intended(&state, PATH).unwrap(), None, "it could be either");

        // Each time a card is connected, the lookups by path follow it.
        assert_eq!(see(&state, PATH, "one").binding.unwrap().hardware_id, "analogue_pocket");
        assert_eq!(state.store.get_card_binding(PATH).unwrap().unwrap().hardware_id, "analogue_pocket");
        assert_eq!(see(&state, PATH, "two").binding.unwrap().hardware_id, "game_bub");

        let later = unix_now() + 60;
        wait(&state, "for-one", Some("one"), later);
        assert_eq!(waiting(&state, &see(&state, PATH, "one")), (vec!["for-one".into()], vec![]));
        assert_eq!(waiting(&state, &see(&state, PATH, "two")), (vec![], vec![]), "known to be for another card");
    }

    #[test]
    fn a_card_mounted_elsewhere_still_gets_its_changes() {
        let state = state();
        see(&state, PATH, "one");
        wait(&state, "a", Some("one"), 1);
        let moved = format!("{PATH} 1");
        let card = see(&state, &moved, "one");
        let queued = state.store.list_offline_intents(None, None).unwrap();
        let (mine, _) = meant_for(&seen(&card), queued);
        assert_eq!(mine[0].card_key, moved);
    }

    #[test]
    fn older_entries_and_formatted_cards_wait_for_an_answer() {
        let state = state();
        see(&state, PATH, "before");
        wait(&state, "old", None, 1);
        wait(&state, "formatted", Some("before"), 2);
        let card = see(&state, PATH, "after");
        let both = vec!["old".to_string(), "formatted".into()];
        assert_eq!(waiting(&state, &card), (vec![], both.clone()));

        state.store.offline_intents_are_for(&both, "after", PATH).unwrap();
        assert_eq!(waiting(&state, &card), (both, vec![]));
        assert_eq!(intended(&state, PATH).unwrap().as_deref(), Some("after"), "the card it was before is no more");
    }

    #[test]
    fn no_is_remembered() {
        let state = state();
        wait(&state, "old", None, 1);
        declined(&state, &see(&state, PATH, "one")).unwrap();
        let card = see(&state, PATH, "one");
        assert_eq!(waiting(&state, &card), (vec![], vec![]));
        assert_eq!(state.store.list_offline_intents(None, None).unwrap().len(), 1, "still waiting for its card");
    }

    #[test]
    fn a_card_that_cannot_be_named_is_asked_about_each_time() {
        let state = state();
        let card = see(&state, PATH, "passing-1");
        wait(&state, "now", Some("passing-1"), unix_now());
        wait(&state, "old", None, 1);
        assert_eq!(waiting(&state, &card), (vec!["now".into()], vec!["old".into()]));
        let again = see(&state, PATH, "passing-2");
        assert_eq!(waiting(&state, &again), (vec![], vec!["old".into(), "now".into()]));
        assert_eq!(intended(&state, PATH).unwrap(), None);
    }
}
