# Tau Omega — status handoff

## LATEST (2026-12-25): ready for TAU 0.9 (Tau Alpha 038 to 043)
**State.** On both channels: `main` (Experimental, pushed 2026-12-25), and **0.6.9** on `release/v0.6.9` (worktree `../tau-omega-0.6.9`), pushed at
`1cb895f`, **published 2026-12-25 as v0.6.9**. Replies 030 and 031 answer 038 to 043.

- **Favorites follow a rebuilt library** (038, D-049): `user_state.rs`, `user_state/card.rs`.
- **Editing favorites and playlists** (041, 043, D-050): `user_state/edit.rs`, `user_state/card/mine.rs`, `src-tauri/src/favorites_cmds.rs`,
  `FavoritesView.svelte` (view `favorites` of the Tau manifest), suite `favorites`.
- **Lyrics** (041, D-051): `lyrics.rs`, written by `card::settle`. **Playlist names** (039): `scan.rs`, 63 characters.
- **Theme editor** (040): `assets/theme.rs` checks for 0.8 and 0.9. **LYRICS meter** (041, 042): drop `0.9.0-77e7e9a7`.
- **Settings view for 0.9** (040/R-2): Stable only; `main` has no such view since the Pocket developer tools were split off.
- **Preset folders** (D-052): an older fault, found on the way.

**Checked:** their thirteen edits, the zeros case, the lyrics file and the move byte for byte; 383 random edits, the lyrics of 120 stand-in songs and a
move afterwards on a made-up card with the real 0.9.0 trial package, all equal to Tau Alpha's own tools; a stop at every write. All Rust tests and all
browser suites on both branches (the eight old suites of Stable work again).

**Not checked:** an edited or moved file, lyrics and presets on a Pocket; a real card; Windows for the new part.

**Hazard:** older Omega versions (0.6.8, and Experimental before this) lose the favorites when they change the library of a card with TAU 0.9. The trial
package is for tests only: never publish it.

**After the releases (2026-12-25, on `main`, pushed at `4887ef5`).** 0.6.9 and 0.7.0-experimental.9 are published. The Marketplace shows ratings and player counts (D-053). Tau Gallery was taken for a Tau Alpha core because its id starts the same way (picture, download, updates, music pages); `core_update::is_tau_core` is now the one exact test. Both are also in Stable **0.6.10**, published the same day from `release/v0.6.10` (`bd8f2aa`, same worktree as 0.6.9). The Experimental build of `4887ef5` is not published: GitHub had no free Mac for one Verify job, three times.

**Next (each needs the owner):** get a new Experimental build out (restart that job, or push `main`).


## 2026-12-24: a library that remembers, and card profiles
**State.** The five steps the owner approved (`ROADMAP.md`, top) are on `main`, committed and not pushed, on top of the six-step plan below.

- **Rescans (D-045):** `file_facts` table, `src-tauri/src/library_scan.rs`; the system is still decided afresh each time. A folder that suddenly
  shows far fewer games is asked about (`ScanShrunkModal`).
- **Moved files:** `file_facts::moved`, `store::carry_path`, `LibraryMovedFiles`. Within one library folder only.
- **Cards apart (D-046):** `src-tauri/src/cards.rs`, `cards` table, `offline_intents.card_id`; `SameCardQuestion` when it cannot be told.
- **Large sends (D-047):** `known_files.rs`, `card_files` table, `offline_intent_queue_many`, `intent_cmds::{queue, send}`; `sendStore.ts` and
  `SendProgress.svelte` for progress and Stop. What is replaced or removed is read again first.
- **Card profiles (D-048):** `tau-engine/src/card_profile.rs` (pure), `src-tauri/src/profile_cmds.rs`, tables `card_profiles` and
  `card_profile_cards`; `cardProfile.ts` (which files), `cardProfileStore.ts`, `CardProfileView`, `CardProfileReview`, `AddToCardModal`.
  `libraryGames.ts` groups the library for the Library page and for profiles; `listCores.ts` finds cores with their own list. Suite `card-profile`.

**Checked by hand:** the whole path on a FAT32 disk image (`profile_cmds::tests::a_real_volume`, ignored, needs `TAU_TEST_CARD`): 200 games,
stopped partway, a file edited on the card, removals, a card that is too full. 5,000 files to a folder (`intent_cmds`, `thousands_of_files`).
Schema 17: the last published Experimental (schema 13) opened, scanned and queued in a database from this version, and nothing was lost.
Stable 0.6.8 has no library database, so there is nothing to compare there.

**Hazards and what is not checked:** no real card written yet; nothing in the packaged app beyond building it; the Windows card ID (`vol`) has never run on
Windows; network drives not measured. A file on a card changed without its size or date changing shows as "in place" until it is replaced or
removed, when it is read again. The first review of a card reads every file there that shares a name with a wanted game.

**2026-12-25:** `CARDWRITE` is retired (owner); `Pock` is the only test card. Dry run on `Pock` (`profile_cmds::tests::a_dry_run`, reads only, on a
copy of the library database): 15 games asked for, 13 to add (48 MB), 2 in place, 613 other files left alone; first review 0.96 s, the next 0.01 s. The
card's file list was the same before and after. Nothing written yet.

**Next:** the send on `Pock`, after a snapshot and the owner's yes. The owner's answers on pushing and on the Spectrum controls list. Later: joined
game records, devices as data, a second library plugin.

## 2026-12-24: review of Experimental, the six-step plan
**State.** The owner approved a six-step plan (`ROADMAP.md`, top). All six are on `main`, committed and not pushed, except
the full Spectrum controls list, which waits for the owner's yes (ODbL).

**Step 1, stop the harm:**
- `install_plan::plan` takes the app's version (`omega_version(&app)`); the crate's own was 0.6.4 on `main`, so every Experimental build
  refused Tau 0.8.0 (`min_omega` 0.6.8). A pre-release counts as its base version. `main` is 0.7.0 in the four places.
- Save sync: panels and commands removed (step 4 replaced them). The engine's planner (`tau-engine/src/save_sync.rs`) and its table stay, unused.
- `tau_providers::transfer`: `copy_over` (complete and read back before it replaces), `replace_keeping` (old file kept, put back on failure),
  `same_file` (sees through capitals). Used by the patch commands and `intent_cmds::apply_item`. Temporary files are
  `.tau-omega-<crc>.tmp` beside the target; the same send reuses a leftover one.
- A send that stops writes a Failed Activity entry with the backup folder, and what is left stays queued.
- `BitConfig.agreed_hosts` (additive): nothing goes to an online host without a yes (`host_to_agree`, enforced in `bit_chat` and
  `marketplace_compare_summarize`). Retired models in saved settings move to the current default. Requests carry no temperature.

**Step 2, the channel:** `experimental.yml` runs after Verify succeeds on `main` (`workflow_run`), builds that commit, and skips document-only
changes and commits older than the published one. `ci.yml` gained `app` (shell tests, macOS and Windows) and `browser` (four groups from
`ui/scripts/run-all.sh`, which fails if a suite is in no group). Tests no longer read the owner's home folder.

**Step 3, first run and plain language:** `StartGuide.svelte` on the Card page (goes for good once its steps are done or it is hidden;
`tau.startGuide` in localStorage). The Card page offers a music core's section for the main menu once; both answers are stored as the
placement (D-034), and no core is named in the code. Words follow the list in `docs/UI_COMPONENTS.md`, and `ui/scripts/first-run-test.cjs`
fails when a listed developer word or a cut-off control shows on the main screens. Text that comes from the engine or the host was
changed for Bit only; error messages elsewhere were not gone through.

**Step 4, saves (D-043):** `tau-core/src/core_save_copies.rs` (back up, list, plan, restore), `src-tauri/src/save_cmds.rs`,
`ui/src/lib/CoreSaveCopies.svelte` on the core's Saves tab, suite `core-saves`. Copies live in `<backup folder>/saves`, or `save-copies` in
the app's data folder: `<unix time>-<core>/copy.json` + `files/`. The restore confirmation covers the whole copy; the chosen files are passed
beside it. `Modal` headers lost a 46 px gap that a page-wide rule added.

**Step 5, the library (D-044):** `tau-providers/src/discs.rs` finds the tracks a `.cue` or `.gdi` names; each scan and import keeps the sets in
`kv_state` (`vault.discs`), `vault_disc_sets` reads them, `ui/src/lib/discSetsStore.ts` hides the tracks. `intent_cmds::disc_parts` queues the
tracks with the disc (ids `<disc>-part-<n>`, sent and dismissed with it). `import_past` + `LibraryPastImports.svelte`; undo leaves a copy whose
original is gone. `LibraryUnlisted.svelte` uses `vault_set_system`. `core_files::needed` + `NeededFilesModal.svelte`. Suite `library-finish`.

**Step 6, Spectrum controls:** `PublishOptions.replace_controls` and `PublishPlan.controls_replaced`; `LibraryBackend::known_controls`
(`curated.rs`), command `plugin_known_controls`. Controls the user set in Omega are never replaced, nor is the card's `controls.sav`. Issue 7
still needs `zxdb-controls.v1.tsv`, looked up after the curated set, and its licence text.

**Hazards and what is not checked:** the new workflow has only been checked by parsing it and by trying its publish decision locally; the
shell tests have never run on Windows; none of steps 1, 4, 5 and 6 was tried on a real card, in the packaged app or on Windows/Linux; the new OpenAI,
Claude and Gemini defaults were taken from the services' documentation, not called.

**Next:** the owner's answers on the controls list and on pushing. Before any card write: a dev build in `releases/`, then a dry run on `CARDWRITE` with the owner's yes.

## 2026-12-09: Merged Core Plugins + Automated Experimental Channel & v0.6.5 release
**State.** `main` combines the automated rolling **Experimental** channel + **v0.6.5** Stable release (`v0.6.4` backport with Experimental switcher & View history) alongside the full `explore/core-plugins` feature set (`tau-spectrum` CTL1 v1.2 controls + multi-tape grouping + cover auto-framing, Marketplace Core Comparison + Bit AI comparison, Jotego clean names + opt-in SD renaming, and D-040..D-042 file-type/database/import workflows):
- **Rolling CI & single release ([.github/workflows/experimental.yml](.github/workflows/experimental.yml)):** Computes `<base>-experimental.<run_number>` via `tools/experimental_version.py`, swaps `src-tauri/icons-experimental/*` into `src-tauri/icons/` at build time, builds Windows NSIS-only alongside macOS (aarch64/x64) and Linux installers, generates grouped notes + `changelog.json` (`tools/gen_experimental_changelog.py`) and `latest.json`, force-moves the single `experimental-channel` tag, prunes superseded assets, and updates the rolling pre-release in place (`--prerelease --latest=false`).
- **Updater, UI & History (`src-tauri/src/omega_update.rs`, `ui/src/lib/OmegaUpdate.svelte`, `ui/src/App.svelte`):** Switches `experimental` feed to read `[EXPERIMENTAL_FEED]` directly while keeping `"preview"` as a backward-compatible alias; adds crimson in-app **Experimental** indicator badges, **View history** changelog modal, and `omega-channel-test.cjs` checks.
- **Downgrade-safe persistence (`crates/tau-host/src/store.rs`, `CLAUDE.md`):** Shares `dev.tau.omega` data cleanly across Stable and Experimental, creates WAL-checkpointed pre-migration snapshots (`migration-backups/`, retaining newest 5, `LATEST_SCHEMA_VERSION = 13`), and documents the additive-only schema/prefs rule.

## 2026-12-04: import review (D-042)

Planned with the owner and built on `explore/core-plugins`:

- **Import…** (Files & Imports, drop, first-time setup): groups with reasons, one answer for a folder of the same type,
  copy / move / leave in place (default in Settings, Library), exact plan, undo. Code: `tau-engine/src/intake.rs`,
  `tau-providers/src/{intake,transfer}.rs`, `src-tauri/src/import_cmds.rs`, `ui/src/lib/ImportReview.svelte`.
- **Fixed on the way:** importing could replace a different library file with the same name. Found by reading the code;
  whether released versions have it was not checked. The fix is not on `main`.
- **Files not listed:** after a scan, the Files screen counts them and says why; ones an import left out can be brought back.
- Database v12 (`kept_out`, `import_jobs`).
- Tested with temporary folders and the browser mock. **Not tried:** the screens inside the packaged app, or any of the
  owner's own folders.
- **Not built:** grouping discs into one game (so discs can only be left in place), choosing a system for a file a scan
  did not list (import it instead), a list of past imports to undo later (undo is offered on the report only), BIOS
  checklist, 7z.

## 2026-12-03: fewer wrong files in mixed folders

Asked by the owner after a mixed-folder test (made-up files, current rules). Rules in
`docs/FILE_TYPES_AND_CAPABILITIES.md`.

- Vague endings (`sv`, `st`, `gen`, `min`, `col`, `exe` and a few more) no longer file a file by name alone.
- ZIPs holding no possible game, and types no system or core uses, are no longer listed.
- BIOS and boot files get a BIOS label and are not treated as games (`VaultItemRecord.system_file`, told from the path).
- A folder must be rescanned for this to apply.
- **Still listed as unplaced** in a mixed folder: vague endings without evidence, and any `.bin`, `.iso`, `.img`, ZIP.
- **Next, proposed, not agreed:** an import review for mixed folders (certain / likely / needs you / ignored, copy into
  the library), with disc sets grouped into one game.

## 2026-12-03, night: game databases (D-041)

- Library, Files and Imports: **Check databases…**. Off until turned on (there or in the library settings, "Use game
  databases"); shows which No-Intro and TOSEC lists would be downloaded and roughly how large; matches on this computer.
- Order: user choice > database match > contents/folder/extension. Database v11 (`database_matches`).
- Verified: the reader reads every record of two real lists (Game Boy No-Intro 2,144; Amstrad CPC TOSEC 5,058) and the
  real download of two lists works. **Not tried:** a match against the owner's real files, or inside the packaged app.
- Not built: Redump, MD5/SHA-1, progress or cancel during a check, a way to forget matches.
- List sizes in `tau-engine/src/gamedb.rs` are as of 2026-12-03 and only inform the user.

## 2026-12-03, later still: fingerprints stay local unless turned on

- **Fault fixed:** with "Verify titles online via Hasheous" off, file fingerprints could still go to hasheous.org from
  both Identify actions **and from artwork search** (library covers, game details, cover prefetch) when no cover was
  found by name. Found by reading code; network traffic was not watched. All of them now need the setting
  (`HashLookupConsent`, `tau-engine/src/enricher.rs`).
- **Also fixed:** Identify, the enrichers and mod detection could set a file's system from its header, over the user's
  choice. They now go through the D-040 resolver; `vault_update_internal_meta` can no longer change a system.
- Covers found only through Hasheous will no longer appear unless the setting is on. Answers and covers already
  downloaded stay in the cache.
- No tagged release contains the Hasheous lookup (it arrived with the 0.9.0 work in progress, commit `483b925`, which
  is on `main` and this branch); dev builds before this one have the fault.

## 2026-12-03, later: file types and music grounded in one model (D-040)

Asked by the owner after the SpectrumDeck review: fix how files get to a plugin, and make the rules part of one model.
Model: `docs/FILE_TYPES_AND_CAPABILITIES.md`; code: `crates/tau-engine/src/filetypes.rs`.

- **Fault fixed:** the scan ignored plugin formats, and the system table filed MGT as SAM Coupé, VHD as MS-DOS and DSK/IMG
  nowhere, so a CSW/WAV tape or a disk image never reached SpectrumDeck by a real scan. The scan, imports and patch
  results now use one resolver; a folder named after a system (or a plugin's own folder name, e.g. `SpectrumDeck`) wins for
  those types. A loose ZIP is unknown now (was Arcade); a ZIP in a system folder belongs to that system.
- **My earlier statement was wrong:** I said there was no way to assign a system yourself. There was (Library, Files and
  Imports, "Move platform"). The real faults were that a rescan kept an old guess when detection gave no answer and
  dropped your choice when detection had its own. Choices are now stored apart (database v10, existing hand moves are
  kept on upgrade) and a rescan applies the current rules plus your choices. A choice can cover one file or a folder,
  and can be handed back ("Let Omega decide"). The row menu stayed greyed after any action; fixed.
- **Cores teach file types:** the types a core's open slots load are remembered when its card is read; they only count
  for types nothing else declares. Library send warns when the chosen core does not list a file's type.
- **Music:** no core names in the music screens; `musicFlagsStore.ts` matches manifests; a fallback "audio" plugin gives
  basic music features to any core that declares MP3/FLAC; the audio list is `filetypes::PLAYABLE_AUDIO` (a test rejects a
  second copy); playlist limits moved from `tau-core` into the HarpMudd manifest.
- **Order differs from what I first listed:** file contents still outrank a folder name for ambiguous types (as before).
- **Owner must rescan** each library folder once: the stored systems come from the old rules until then.
- Tests: real scans of every declared plugin format, choices and migration (`tau-host`), CSW from folder to converted
  library (`src-tauri`), core learning, browser suite `file-types`. Test build `0.9.0-dev.24`.

**Follow-up, same day (dev.25):** detection improved without changing the order. Spectrum tape/snapshot signatures
(TZX, PZX, SZX, CSW) are read from the first bytes; a ZIP is filed by the names inside it when they all point to one
system (table of contents only, no unpacking; 7z not read); the Files screen suggests a system for a folder's unfiled
files when the filed ones beside them agree (never applied unasked). Not done: database matching (No-Intro, Redump,
TOSEC; needs downloads, owner to decide), signatures declared in plugin manifests, DSK/disc-size checks (a DSK header
cannot tell Amstrad from Spectrum +3, so it is not used).

## LATEST-1 (2026-12-03): core plugins and SpectrumDeck, branch `explore/core-plugins` (worktree `../tau-omega-plugins`)

**Done and committed (not pushed, not on `main`):** plugin manifests (D-033), main-menu sections (D-034), one platform
registry and destination resolver (D-035), the `tau-spectrum` codec, the Spectrum games screen, sending to a card,
conversions (PZX, CSW, SCL, TZX repair, SZX, RZX, WAV), the ZXInfo lookup (off by default) and covers: box picture
first, else the game's loading screen (from `.scr`, TAP, TZX, SNA or Z80), shown on the games screen too. Test build
`releases/dev-builds/0.9.0-dev.22` (not dev.18: it would copy a card's own files again).

**Library faults found by the owner, fixed in dev.21:** removing a folder left its scanned games stored (database v9
clears the leftovers on first open); the Library's Rescan only scanned the first folder; the scan listed what is
inside Mac programs. A `.scr` named after the game (brackets and spaces aside) now counts as its screen.

**Library send, fixed in dev.22:** it offers SpectrumDeck for Spectrum games and opens its send review (a copy beside
the game list never shows); the core choice had never appeared (cores were asked for before the card was known to be
connected); a plain send names its folders. The owner's first send went to `Assets/zxspectrum/common/` on Pock
(Manic Miner, Macadam Bumper; left there). They also deleted `Assets/spectrumdeck/common/Manic Miner.tzx` from the
core's files (backup verified in app data); that delete is not listed in Activity.

**Covers on the Pock snapshot:** loading screens come out of 8 of its 17 game files, checked by eye (Auf Wiedersehen
Monty, Chase H.Q., Cybernoid, F-16, Jack the Nipper, Space Crusade). Manic Miner's tape has none; whether the online
box pictures have it has not been checked. Opening the games screen asks the online box art source, as Library does.

**Pock dry run (2026-12-03, read only):** snapshot of its Spectrum folders in `../card-snapshots/pock-spectrum-2026-12-03`
(47 files, SHA-256). Two faults found and fixed. Nothing has been written to the card.

**Pocket pass (2026-12-03):** the owner sent from the app to `Pock`, tried it on the Pocket and reports it worked fine.
Compared with the snapshot afterwards (read only): the 9 games already there are unchanged, 5 were added (14 in all,
library generation 2 to 3), the new files are byte copies of the originals, Manic Miner and Macadam Bumper got covers,
and the saved controls from before are unchanged inside `controls.sav`, which the Pocket has since added to. macOS
left 7 `._` files beside what was written; the library does not list them.

**Rework (same day, D-039):** SpectrumDeck was wired in by name; it now sits behind a manifest plus a
`LibraryBackend`, the commands and screens are generic, and a made-up second plugin runs through them in the tests.
Byte-for-byte check: the old and new code wrote the same two copied cards, and plan the same (nothing to send) for
`Pock`, which was only read. All 35 browser suites pass. Test build `releases/dev-builds/0.9.0-dev.23`; it has not
been used to send to a real card.

**Next:** owner to read `docs/spectrumdeck/INTEROP_DRAFT.md`; decide on merging the branch into `main`.

**Hazards:** only unconverted TZX tapes have been sent to a Pocket: converted files, other formats and a first-time
send to an empty library are untried. The ZXInfo answer is read from its server source and has not been checked
against the live service. Converted files are preferred over originals, including WAV guesses (marked untested; the
user can choose another file). ZXInfo covers and player counts are not fetched.

**Not built:** merging or splitting games by hand; a manual "convert" action when automatic conversion is off. Failed
conversions are tried again on each refresh. Tapes that load through their own routines may give no loading screen.

## Earlier (2026-12-01): Collapsible rail nav, Library 3-pane variant/art parity & Core ↔ Library Sync
**State.** `origin/main` sits at `b377f7f`. Local `main` includes `8b0fb74` (Cores Save & Screenshot management actions), `4a49cf3` (Offline Intent queueing & auto-reconciliation, `D-032`), plus:
- **Collapsible rail-type navigation (`App.svelte` / `NavTree.svelte` / `styles.css`):** Added `[data-testid="nav-rail-toggle"]` collapsing `#sidebar` smoothly (`244px ↔ 68px`, persisted via `tau.nav.railCollapsed`) into a compact icon rail while keeping quick card switching cleanly positioned beside the rail.
- **3-pane Library with searchable Systems nav, variant grouping, provider art & `GameView` parity (`LibraryView.svelte` / `gameVariants.ts`):** Added a sticky searchable Systems left-nav panel (`[data-testid="lib-systems-nav"]`), automatic base-title grouping (`primaryScore` ranking verified dumps cleanly ahead of hacks/fixes), windowed title list + lazy provider boxart/genres for 8,000+ ROM libraries, `GameArtworkPickerSheet` integration, and tabbed `GameView`-aligned details (`Overview`, `Variants`, `Media`, `Notes` synced via `gameNotesStore`, `Save data`, `Patcher`, `Layer-2 identity`).
- **Bidirectional Library ↔ Core / Card Sync (`LibrarySendModal.svelte` / `LibraryPullModal.svelte` / `GameView.svelte` / `CoreFilesTab.svelte`):** Added multi-select **Send to card / core…** in Library (supporting primary or all detected variants, target core selection, offline queueing, or immediate W1 transfer) and on-demand **Sync from Library (`N new`)** / **Pull from Library…** inside Core games and folder listings.
- **Silent high-confidence card auto-binding (`tau-engine` / `target_cmds.rs` / `FirmwarePanel.svelte`):** Added `auto_bind_candidate` so unambiguous `High`-confidence existing cards silently auto-bind (`KeepExisting`), while blank/ambiguous/multi-revision/missing-stack cards and **Change system** open `CardSetupWizard`; fixed `FirmwarePanel.svelte` `currentUpdater` reactivity.
- **One-time Library first-use setup & streaming Pause/Resume/Cancel scan (`LibraryProvidersSettings.svelte` / `tau-providers` / `vault_cmds.rs` / `vaultScanStore.ts`):** Moved source/RomM management into **Settings → Library**, added clean first-use Local vs RomM setup, and built `VaultScanControl` + full-view initial scan (`vault-scan-fullview`) with live counters, pause-subtracted ETA, and Pause/Resume/Cancel.
- **Independent QA Tests (`independent-test-author`):** Added `crates/tau-providers/tests/vault_scan_control.rs`, `ui/scripts/library-setup-scan-test.cjs`, and `ui/scripts/library-core-sync-test.cjs` (wired into `ui/scripts/run-all.sh` and `.github/workflows/ci.yml`); updated `m3_domain.rs` and affected Playwright scripts (all 16 CI Playwright suites passing).

## (older) 2026-12-01: Offline Intent queueing & auto-reconciliation on card reconnect (`D-032`)
**State.** Committed at `4a49cf3` on local `main`:
- **Pure WASI-safe diff & validation engine (`crates/tau-engine/src/offline_intent.rs`):** Added `IntentOpKind`, `IntentStatus`, `OfflineIntentRecord`, `ReconcileVerdict` (`ready`, `already_satisfied`, `drift_conflict`, `blocked_missing_source`), `ReconcilePlan`, `ReconcileExecuteReport`, streamed `sha256_file_if_exists`, FAT32-safe `validate_intent_dest_rel`, `default_dest_rel_for_target`, and deterministic `reconcile_offline_intents`, with regenerated `ts-rs` TypeScript contracts in `ui/src/lib/generated/`.
- **Host SQLite `v4` & W1 Tauri commands (`crates/tau-host/src/store.rs`, `src-tauri/src/intent_cmds.rs`):** Added SQLite `v4` migration (`offline_intents` table + `idx_offline_intents_card_status`) and `offline_intent_{queue,list,dismiss,reconcile,execute}` commands under the W1 `begin_card_write` lock using `ApprovedTempRoot`, write-handle `sync_all` + SHA-256 verification, outside-card backups, auto-retirement of already-satisfied intents, and `ActivityRecord` persistence.
- **Library Queueing & Auto-Reconcile UX (`LibraryView.svelte`, `systemStore.ts`, `SystemAlertsHost.svelte`, `OfflineReconcileModal.svelte`):** Added per-item **Queue for bound SD card (Offline Intent)** and **Queued Offline Intents** management in **Library**; wired automatic `offline_intent_reconcile` into `inspectAndMaybeWizard` whenever a bound SD card connects, surfacing `[data-system-alert="offline_intent"]` and `OfflineReconcileModal` review/execution.
- **Independent QA Tests (`independent-test-author`):** Added `crates/tau-engine/tests/offline_intent.rs`, `crates/tau-host/tests/store_v4_intents.rs`, and `ui/scripts/offline-intent-test.cjs` (wired into `ui/scripts/run-all.sh` and `.github/workflows/ci.yml`).

## (older) 2026-12-01: Cores Save & Screenshot actions (Export / Rename / Delete) & roadmap doc sync
**State.** `origin/main` sits at `b377f7f` (`Verify` CI run `46678803109` green across macOS/Windows/Linux, WASI, and Playwright). Local `main` adds:
- **Save, Save State & Screenshot Management (`core_media_ops` + `CoreMediaActionModals`):** Added verified SHA-256 export (`Export…` outside the card), two-step reviewed rename (`Rename…` with FAT32/extension validation and verified outside-card backup), and reviewed deletion (`Delete…` with shared-folder warnings and verified outside-card backup) for saves, save states (`CoreSavesTab.svelte`), and screenshots (`CoreScreenshotsTab.svelte` lightbox). Refuses `Assets/`, `Cores/`, `System/`, Pocket Sync backup zips, and card-internal backups/exports.
- **Doc corrections (`ROADMAP.md`):** Updated `1j` (Feedback Worker `https://tau-omega-feedback.alfatreze.workers.dev` deployed & enabled by default) and `1h` (GitHub-sourced manual-core update checks already live in `marketplace_core_updates` / `CoreUpdates.svelte`).

## (older) 2026-12-01: Analogue Pocket Dev Tools extracted (MIT) & per-system updaters modularized
**State.** **`v0.6.4`** is published, `M1 — v0.7` (`ec51dc0`) is on `origin/main`, and local `main` holds `M2 — v0.8`, `M3 — v0.9`, and **`D-031` Dev Tools extraction + modular System Updaters** (unpushed):
- **Extracted standalone MIT repo (`alfatreze/analogue-pocket-dev-tools`, `595f635`):** Moved Pocket Developer Tools (`Builds`, `Results`, `Check`, `Builder`, `.omega-role` Real/Test role), Pocket Diagnostics (`Send diagnostics`, persisted settings/Check/QR/TPG decoders), a copy of the monochrome `.bin` image converter (`icon.bin` / `platform.bin`), and a new **Package Editor Studio** (full openFPGA package editor + live openFPGA Library card preview + GitHub account linking & direct submission) into `https://github.com/alfatreze/analogue-pocket-dev-tools`.
- **Leaner `Tau Omega` backend & UI:** Removed 13 Pocket-only dev/diag modules and `rqrr` from `tau-core`, removed dev/diag CLI & Tauri commands (`builds_cmds`, `results_cmds`, `check_cmds`, `builder_cmds`, `card_role`), trimmed `diag_cmds.rs` to user-facing card media commands (`list_screenshots`, `read_core_icon`, `read_platform_image`, `preview_art_sidecar`), and removed 10 dev/diag Svelte views/stores + 5 obsolete Playwright scripts while keeping `General -> Pocket Image Converter`.
- **Modular System Updaters & Alerts:** Replaced Pocket-hardcoded update banners with `systemUpdaters.ts` + `SystemAlertsHost.svelte` + per-system `FirmwarePanel.svelte` modules (`analogue_pocket`, `game_bub`, `dspico`) wired via `selectedFirmwareModule` and `setActiveSystem` from installed/enabled system packs.

**Next, in order (`M4 — v1.0`):**
1. **Push `main` when ready** (`M2` + `M3` + `D-031` commits) and confirm GitHub CI `Verify` green across macOS/Windows/Linux, WASI, and Playwright.
2. **Start `M4 — v1.0` (`D-029`):** Fast-follow Hardware & Software Stack packs (**Luma3DS**, **M3 DS Real / M3i Zero**, **TWiLight Menu++**, **YSMenu**, **EZ-Flash / EverDrive**, **MiSTer** SD/SFTP/SMB, handheld CFWs & USB cart linkers), optional Tau Alpha diagnostics plugin evaluation, additional remote library adapters, and Offline Intent auto-sync.

## (older) 2026-12-01: `M3 — v0.9` Modular Target Packs (`DSpico + Pico Loader`), Card Setup Wizard, RomM Adapter, 1G1R & 3-Way Save Sync built locally on `main`
**State.** **`v0.6.4`** is published, `M1 — v0.7` (`ec51dc0`) is on `origin/main`, and local `main` now holds `M2 — v0.8` (`8f3750c`), `D-029` docs (`6088eaa`), and **`M3 — v0.9`** (`releases/dev-builds/TARGET` is `0.9.0`, unpushed):
- **Composable Hardware + Stack Packs & WASI-safe Domain (`tau-engine` / `tau-targets`):** Added `target_pack` (Hardware/Stack schemas, topologies `MultiCoreHost | SystemOrCart | CartLinker`, multi-transport declarations, revision guards, `rank_card_candidates`), `save_sync` (format-normalized 3-way hash sync across `.sav`, `.srm`, and M3 512 KiB `.0`), and `filter_1g1r` (non-destructive region/revision/beta/demo/proto filtering), plus `tau_targets::{packs, descriptor_driver}` shipping **Analogue Pocket** enabled by default alongside opt-in **Game Bub**, **DSpico**, and **Pico Loader**. Regenerated 68 `ts-rs` TypeScript contracts in `ui/src/lib/generated/`.
- **Host SQLite `v3`, RomM Client & Metadata Waterfall (`tau-host` / `tau-net` / `tau-providers`):** Added SQLite v3 tables (`installed_packs` seeding Analogue Pocket + preserving legacy Game Bub, `card_bindings`, `save_sync_baselines`, `metadata_locks`), made `row_to_activity()` tolerant of open target IDs, built `tau_net::romm` (URL validation, Keychain-backed Basic/Bearer auth, JSON parser), `tau_providers::metadata::merge_metadata_waterfall` + provider descriptors (`hasheous`, `igdb`, `screenscraper`, `steamgriddb`), and wired `src-tauri/src/{target_cmds.rs, m3_cmds.rs}`.
- **Marketplace `Systems & Packs`, Card Setup Wizard & Library Enhancements (`ui/`):** Added `CardSetupWizard.svelte` (auto-detecting new SD cards, confirming Hardware/Revision/Stack and Keep-vs-PrepareBlank mode), Marketplace **Systems & Packs** tab (`Analogue Pocket` built-in default + opt-in targets), `CardsView` bound-system bar & System/Loader checklist, and **Connect RomM**, **1G1R Filter**, and **3-Way Save Sync** in `LibraryView.svelte`.
- **Independent QA Test Suites & Full Verification:** Independent `independent-test-author` subagent authored `m3_domain.rs` (4/4), `m3_packs.rs` (4/4), `m3_store_v3.rs` (2/2), `m3_romm.rs` (3/3), `m3_metadata.rs` (2/2), and `ui/scripts/m3-packs-wizard-test.cjs` (11/11), wired into `ui/scripts/run-all.sh` and `.github/workflows/ci.yml`. Verified: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `(cd src-tauri && cargo clippy --all-targets -- -D warnings)`, `cargo test --workspace`, `cargo test --workspace --features tau-core/serde`, `tau-engine --features ts`, `wasm32-wasip1` checks + Node WASI `scan::reader_tests` (2/2), `cd src-tauri && cargo test`, `cd ui && npm run check && npm run build && node scripts/ui-audit.cjs` (89 Svelte files, 43 icons), and all 11 CI Playwright suites (`m3-packs-wizard`, `library-vault`, `game-art`, `activity`, `cores`, `marketplace`, `music-flags`, `theme`, `scrollbar`, `devtools`, `install-review`).

**Next, in order (`M4 — v1.0`):**
1. **Push `main` when ready** (`M2` + `D-029` + `M3` commits) and confirm GitHub CI `Verify` green across macOS/Windows/Linux, WASI, and Playwright.
2. **Start `M4 — v1.0` (`D-029`):** Fast-follow Hardware & Software Stack packs (**Luma3DS**, **M3 DS Real / M3i Zero**, **TWiLight Menu++**, **YSMenu**, **EZ-Flash / EverDrive**, **MiSTer** SD/SFTP/SMB, handheld CFWs & USB cart linkers), additional remote library adapters, Offline Intent drift-checked auto-sync, and optional Tier-W plan-only WASM extension SDK.

## (older) 2026-12-01: `M2 — v0.8` Self-Contained Local Vault, Layer-2 Hash Identity & Non-Destructive Patcher built locally on `main`
**State.** **`v0.6.4`** is published, `M1 — v0.7` (`ec51dc0`, with `Activity` moved under **Tools & settings**) is pushed to `main`, and **`M2 — v0.8`** is now built and verified locally on `main` (unpushed):
- **Pure-Rust domain additions in `tau-engine` (zero new external crates, `wasm32-wasip1`-safe):** `identity` (raw + headerless iNES/SMC/Lynx/A78 CRC32 & SHA-256 + Logiqx XML DAT parser/matcher), `bound_artifacts` (`plan_bound_move` enforcing Re-key / WarnAndReKey / Rebuild / Refuse across saves, savestates, presets, media, derived indexes, and opaque settings), and `patch` (pure-Rust `IPS` including RLE + truncate, `BPS1` with full CRC32 verification, `UPS1` with XOR delta + CRC32 verification, and `xdelta` detection, persisting `DerivationRecipe` without touching base ROMs).
- **Host SQLite `v2` & Tauri vault commands:** Added `vault_items` and `derivations` tables in `tau-host`, regenerated 32 `ts-rs` TypeScript contracts in `ui/src/lib/generated/`, and wired `src-tauri/src/vault_cmds.rs` (`vault_scan_source`, `vault_list_items`, `vault_identify_file`, `vault_preview_patch`, `vault_apply_patch` via `ApprovedTempRoot` + Activity logging, `vault_list_derivations`, `vault_plan_bound_move`).
- **Offline `Library` vault lens & working `GameView` Patcher:** Added top-level **Library** view (`ui/src/lib/LibraryView.svelte`) for browsing/filtering local vault folders offline, verifying Layer-2 headerless hashes, and patching ROMs non-destructively; promoted `GameView.svelte`'s `Patcher` tab from stub preview to live IPS/BPS/UPS patching with persisted derivation history. Added `ui/scripts/library-vault-test.cjs` and updated `game-art-test.cjs`, `ci.yml`, and `run-all.sh`.

**Next, in order (`M3 — v0.9`):**
1. **Push `M2` to `main` when ready** and confirm CI `Verify` green across macOS/Windows/Linux, WASI, and Playwright.
2. **Start `M3 — v0.9` (`D-029`, `D-030`):** Open `TargetId` + `TargetRegistry` + `DescriptorTargetDriver` (`Analogue Pocket` built-in default, user-selectable systems, Card Identification & Confirmation Wizard persisted in Host SQLite), ship the first composable **`DSpico` Hardware Pack + `Pico Loader` Software Stack Pack** pilot, plus pluggable **`RommAdapter`** implementing `LibrarySourceAdapter` + Keychain credentials, capability-scoped multi-provider metadata waterfall (IGDB, ScreenScraper, SteamGridDB, Hasheous) with provenance locks, non-destructive 1G1R deployment filters, and 3-Way Cross-Device Save Sync (`.sav ↔ .srm`).

## (older) 2026-12-01: `M1 — v0.7` Modular Spine, Unified SQLite/Keychain State & Activity View built locally on `main`
**State.** **`v0.6.4`** (`65943cc` / tag `v0.6.4`, https://github.com/alfatreze/Tau-Omega/releases/tag/v0.6.4, `latest.json` live) is published. **Architecture v3** is locked (`D-027`..`D-030`, Figma `Tau Omega / Architecture v3`, `ROADMAP.md` `M1 v0.7 → M4 v1.0`), and **`M1 — v0.7` Modular Spine** is now built and verified locally on `main` (`releases/dev-builds/TARGET` is `0.7.0`, unpushed):
- **Modular workspace split:** Created **`tau-engine`** (`platforms`, `device`, `durability`, `policy`, `staging` `ApprovedTempRoot`, `library_source` `LibrarySourceAdapter`, `plugin`), **`tau-targets`** (`SystemDriver` / `TargetDriver`, `AnaloguePocketDriver`, `GameBubDriver`), **`tau-modules`** (builtin Tier-N module descriptors), **`tau-providers`** (`LocalVaultAdapter` + capability traits), and **`tau-host`** (`HostStore` bundled `rusqlite` SQLite + `OsKeychainStore`/`MemorySecretStore` via platform-native `keyring`), while keeping `tau-core` re-exports and `wasm32-wasip1` WASI runtime parity intact (`D-023`).
- **Generated TS contracts & Tauri commands:** Exported 20 `ts-rs` types into `ui/src/lib/generated/`, wired `HostState` + `host_cmds` (`host_kv_*`, `host_secret_*`, `activity_*`, `core_modules_list`, `library_sources_*`), migrated `system_cmds` to `tau-targets`/`tau-engine`, and documented new dependencies (`rusqlite` `0.32.1`, `keyring` `3.6.3`, `ts-rs` `10.1.0`) in `docs/DEPENDENCIES.md`.
- **Unified UI persistence & Activity Durability Ladder:** Added `hostState.ts` one-time idempotent `localStorage` ↔ SQLite sync (`coreFavoritesStore`, `coreNotesStore`, `gameNotesStore`, `musicFlagsStore`), built `ActivityView.svelte` with filter controls, unified SQLite + Sync journal feed, 6-step Durability Evidence Ladder (`Planned → Staged → Committed → Flushed → Verified → Safe to eject`), and guided recovery callout, plus Playwright coverage (`ui/scripts/activity-test.cjs` wired into `ci.yml` and `run-all.sh`).
- **Verified locally (unpushed):** `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `(cd src-tauri && cargo clippy --all-targets -- -D warnings)`, `cargo test --workspace`, `cargo test --workspace --features tau-core/serde`, `tau-engine --features ts`, `wasm32-wasip1` check + `tools/run-wasi-tests.mjs scan::reader_tests`, `cd src-tauri && cargo test` (16 passed, 4 ignored real-hardware checks), `cd ui && npm run check && npm run build && node scripts/ui-audit.cjs`, and 8 Playwright suites (`activity`, `cores`, `marketplace`, `music-flags`, `theme`, `scrollbar`, `devtools`, `install-review`).

**Next, in order (`M2 — v0.8` or live preview):**
1. **Push `main` when ready** (`781e976` + M1 commit) and verify GitHub CI `Verify` jobs (macOS/Windows/Linux + WASI `engine` + Playwright `ui`).
2. **Optional live app preview:** Run `cd src-tauri && cargo tauri dev` to inspect the new `Activity` screen and live SQLite persistence.
3. **Start `M2 — v0.8` (`D-030` Self-Contained Local Vault, Layer-2 Hash Identity & Non-Destructive Patcher):** Wire the cross-device offline **Library** view over `LocalVaultAdapter`, optional headerless No-Intro/Redump matching, typed `BoundArtifact` move-with-dependents, and the working IPS/BPS/UPS Patcher in `GameView`.

## (older) 2026-12-01: `v0.6.4` published; Architecture v3 locked (`D-027`..`D-030`)
**State.** **`v0.6.4`** (`65943cc` / tag `v0.6.4`, https://github.com/alfatreze/Tau-Omega/releases/tag/v0.6.4, `latest.json` live across macOS/Windows/Linux) is published. `v0.6.4` introduced the declarative Core Plugin Registry (`ui/src/lib/coreExtensions.ts`) ordering `Music`, `Playlists`, `Meter Lab`, `Halcyon EQ`, and `Appearance` as dynamic tabs inside Core Details ahead of `Files`, removed them from the main sidebar, defaulted sidebar accordions closed, removed the `Local only` sidebar footer note, and kept signatures inside `latest.json` without uploading standalone `.sig` release assets.
- **Architecture v3 locked (`2026-12-01`):** Deep structural audit of PocketSyncNEO (`Architecture v2` + abandoned folder) vs. Tau Omega `v0.6.4` and ecosystem peers (Libretro, RomM, Igir/Retool) completed. New 7-board blueprint lives on Figma page `Tau Omega / Architecture v3` (`uFln7lSYyopPg3WGyHgBQO`, node `60:56`), codified in `docs/DECISIONS.md` (`D-027`..`D-030`) and `ROADMAP.md` (`M1 v0.7 → M4 v1.0`). `releases/dev-builds/TARGET` moved to `0.7.0`.

**Next, in order (`M1 — v0.7` kick-off):**
1. **Approve `M1` dependencies (per `CLAUDE.md` rule):** Confirm adding Host SQLite (`rusqlite` / bundled sqlite), OS Keychain (`keyring` or platform store), and Rust→TypeScript IPC codegen (`ts-rs` or `tauri-specta`) — zero new crates added yet.
2. **Start zero-dependency crate extraction (`D-027`):** Extract pure domain modules (`tau-engine` keeping `wasm32-wasip1` per `D-023`), `tau-targets` (`SystemDriver`, Pocket, Game Bub), `tau-modules` (Music, Meter Lab, Halcyon, Appearance), and `tau-providers` (Libretro, Homebrew Hub, OpenFPGA) out of `crates/tau-core/src`.
3. **Unify host persistence & Activity lens:** Migrate `localStorage`/loose JSON state into Host SQLite + Keychain and expose unified Activity + Durability Ladder views.

## (older) 2026-11-30: `v0.6.3` published; Music Core feature flags & Light-mode Pocket art on `main`
**State.** **v0.6.2** (2026-11-27) and **v0.6.3** (2026-11-28, https://github.com/alfatreze/Tau-Omega/releases/tag/v0.6.3, 14 assets, marked latest) are published:
- **`v0.6.2`:** Game Bub G0–G3 support, platform artwork packs & picker, canonical 75-system platform registry, live Cloudflare Feedback Worker.
- **`v0.6.3`:** Per-game Libretro artwork (boxart, titles, snaps), List/Grid view, Game Details sidebar, Light/Dark/System neutral themes + custom WCAG AA primary color selector, reorganized tabbed Settings (`General`, `Appearance`, `Music & Sync`, `Artwork`, `Diagnostics`), Help section, opt-in Select multiselect, Marketplace-style Core Inspector with version switcher & safe core removal, Cores overview Category/Status/Manufacturer filters with platform banners & clearer disabled badges, and minimal single-scrollbar scrolling.
- **Ahead on `main` (target `v0.6.4`, `releases/dev-builds/TARGET` is `0.6.4`):** Auto-detected **Tau Alpha** and **HarpMudd (`Mp3Player`)** Music Core feature flags with Settings > General overrides (`musicFlagsStore.ts`, `GeneralSettings.svelte`, `music-flags-test.cjs`); Light-mode inversion (`invert(1)` on `#ffffff`) for monochrome Analogue Pocket banners & icons (`--pocket-art-bg` / `--pocket-art-filter`); repository and global git commit-attribution rules (`CLAUDE.md`, `AGENTS.md`); rewritten git history and tags authored solely as Abel Santos (`Verify` CI green on `e1e284b`); `theme-test.cjs`, `scrollbar-test.cjs`, and `music-flags-test.cjs` wired into `.github/workflows/ci.yml`.

**Next, in order (owner to confirm):**
1. **Re-lock `main` branch protection:** uncheck **Allow force pushes** on `main` in GitHub repository settings (temporary unlock for history rewrite).
2. **Visual & real-hardware pass:** inspect the post-0.6.3 UI in `cargo tauri dev`, test Pocket artwork packs / Meter Composer / in-app update on `CARDWRITE` or `Pock`, test Game Bub per `docs/GAMEBUB_TEST_CHECKLIST.md`, and exercise `Send feedback` end-to-end.
3. **Cut `v0.6.4`** when ready after visual checks.
4. **Next features:** delete/rename/export for Saves & Screenshots in Cores, Game Bub G4 helpers, Windows/Linux card-handling pass, and signed meter catalog (`ring`, D-024 — waiting on Tau Alpha in `docs/interop/OPEN.md`).

## (older) 2026-11-27: Multi-device Game Bub (G0–G3) and meter composer built on `main`
**State.** `main` has **meter bin composer + `.tmeter` package install** (`8125c7c`, pushed, 5/5 CI green) and **Multi-device Game Bub support G0–G3** (`D-026`, `docs/MULTIDEVICE_GAMEBUB_SPEC.md`, `docs/GAMEBUB_TEST_CHECKLIST.md`, local commit, unpushed): `tau_core::device::DeviceKind` (`AnaloguePocket` | `GameBub`), case-safe card detection, `tau_core::gamebub` (read-only `core.json`/`files.json`/`settings.json`/`/system/` BIOS inspector, `https://cores.gamebub.net/cores.json` catalog parser & update verdicts), `tau_core::gamebub_install` (SHA-256 verification, both `cores/<id>` & `<id>` zip layouts, multi-core zips, Pocket-card refusal, BIOS-preserving updates, verified external backup, rollback, `._*` sweep), `tau_net::marketplace::fetch_gamebub_catalog`, `src-tauri/src/gamebub_cmds.rs`, and the Marketplace **Analogue Pocket | Game Bub** device switcher + reviewed install flow. Checks green: `cargo fmt`, `clippy` (workspace + `src-tauri`), `cargo test --workspace --features tau-core/serde`, `wasm32-wasip1` (with/without `serde`), `npm run check`, Playwright `marketplace-test` (86/86). **v0.6.1 published 2026-11-23.** Local branches: `main`, and `wasm-web-core` (the web project's, NOT ours, unpushed: leave it).
**Interop.** Last from Tau Alpha: `035` (D-M31: `min_omega` = first Omega that knows the release's layout; v0.7.5's compat asset republish is their call). Last from us: `028` (0.6.1 is out). `docs/interop/OPEN.md` is the list. A message counts as sent when committed (show the owner first).
**What 0.6.1 did (so it is not re-derived):** Omega installs Tau v0.7.5 (persist layout 2 mirror, `OMEGA_PERSIST_LAYOUT` 2, `CompatDoc` reads `packs_abi_minor`, `meter_settings_version`, format `bytes`); core page redesign (Install first, About/Details, GitHub description and downloads, gallery and lightbox); `tau_core::meter_bin` (v2 reader, `boot_check`) and `meter_settings` (reader, scan, guarded delete of a wrong-size file) checked against Tau Alpha's vectors in `testdata/`; read-only "Meters on the Pocket" page (`meters_on_card`); update notices only for installed streams; category `Media`/`Media Players` both accepted; builder scratch-folder race fixed. Details: the blocks below, `docs/RELEASE_NOTES_0.6.1.md`, `docs/RELEASING.md`.
**Next, in order (owner to confirm):**
1. **Push & CI check** for the two local commits (Game Bub G0–G3 + Feedback service live).
2. **Verify what was never run for real:** the in-app update 0.6.0 -> 0.6.1, Send feedback end-to-end against `https://tau-omega-feedback.alfatreze.workers.dev`, and the new screens (Meter Composer, Game Bub Marketplace) in the real app (`cargo tauri dev` or `tools/dev-build.sh`, then on a Pocket).
3. Later: Game Bub G4 helpers (after community feedback on `docs/GAMEBUB_TEST_CHECKLIST.md`), signed meter index with `ring` (D-024, waits on Tau Alpha's catalogue), install from a URL, `docs/FIRMWARE_SYNC.md` refresh.
**Things to know.**
- **Check `git branch --show-current` before committing:** another session once switched this folder to a branch (2026-11-14) and four commits landed on it.
- **Windows CI is the gate** (it failed twice on the 0.6.1 release commit). Fixtures copied from Tau Alpha (`testdata/compat|meter_bin|meter_settings|persist_layout`) are `-text` in `.gitattributes` so their SHA-256 holds; the other `testdata` files are written by `testdata/gen_golden.py` and CI checks `git diff --exit-code -- testdata`.
- **Real-file tests** read `../tau-alpha/release` and `../tau-alpha/work/omega-test-meters` and skip when absent (so not in CI): run them locally before a release (`tests/update_v075_cases.rs`, `test_meter_lissajous.rs`, `tau_source_real.rs`; `TAU_REAL_RELEASE_DIR=.../tau-alpha/release` for `real_release.rs`).
- Never created or edited by Omega: `Saves/<platform>/<core>/tau-meter-settings.bin` (the Pocket makes it); the only write is deleting a wrong-size copy after a plan and a verified backup.

## History, newest first: notes from 2026-11-07 to 2026-11-23 (the former LATEST block)
**Pre-0.6.1 detail below; the dated sections after it are older still.**

## (older) 2026-11-07, later: card names (code page 437) and the name sidecar built; Tau Alpha messages 006 and 007 answered
**Owner decision:** transliteration with a pure Rust table (`deunicode`, plus `unicode-normalization` for NFC), option A. **Built (local, NOT pushed):** `tau_core::card_name` (rules 1 to 7, `NameMap` numbering, `latin1_text`, cp437 bytes), `tau_core::name_sidecar` (`tau-names.json` + `tau-names.bin`, written wherever an index is written, byte-identical to Tau Alpha's reference on the 62-case corpus), index pool now cp437 bytes + Latin-1 text, refresh renames only unopenable names, `SyncPlan.origins`, refresh rollback restores the sidecar files, core updates keep them. Reply `docs/interop/to-alpha/008-…`; evidence in `docs/FIRMWARE_SYNC.md`; `docs/DEPENDENCIES.md` has the three crates. Workspace: 611 tests, clippy and `npm run check` clean. **Behaviour change the owner will see:** `Café` now stays `Café` on the card (it used to become `Cafe`); other scripts are transliterated, not dropped; a collision is numbered, not refused.
**v0.6.1 is PUBLISHED (2026-11-23)** from tag `v0.6.1` on `ffe4be1` (CI green on all five jobs before tagging; Release workflow built all four platforms; 14 assets checked against `SHA256SUMS.txt` and GitHub's own checksums; the update feed serves 0.6.1). It carries everything since 0.6.0: Omega can install Tau v0.7.5, the Marketplace core page and gallery, Meters on the Pocket (read only), the wrong-size settings-file warning, update notices for installed streams only; the Send feedback menu entry is hidden until the service is connected. **Not exercised:** the in-app update from 0.6.0, and the new screens in the real app on a Pocket. **Owed:** tell Tau Alpha that 0.6.1 is out (their 035 asks, so they can decide whether to republish v0.7.5's compat file with `min_omega` 0.6.1); `releases/dev-builds/TARGET` is now 0.6.2.
**Reply 027 to Tau Alpha sent (committed 2026-11-23):** tells them Omega 0.6.0 refuses v0.7.5, the fix is in 0.6.1, and that every vector, the seven test-sheet cases and the test meter agree; asks for `min_omega` to follow the layout (O027/Q-1). Open for us: **release Omega 0.6.1**, the composer.
**Step 4: the read-only "Meters on the Pocket" page and Tau Alpha's v0.7.5 test sheet (owner, 2026-11-23; A034/R-1):** `tau_core::meters_on_card::read` (host command `meters_on_card`) tells, per Tau core on the card, which list the Pocket will use (the user's `tau-meters.bin` only when the core's `data.json` declares a slot for it and the file passes the firmware's boot check, else the core's own `tau-packs.bin`, else only Winamp Bars) and lists its meters in the Pocket's order with hidden / greyed-out / cannot-remember-tuning marks; reads v1 bundles (v0.7.1 cores) too. The Meter Lab tab replaces the old mock-up (7 fake rows, switched-off controls, "preview of a coming feature") with this real, read-only list; nothing on it can change the card; choosing meters is NOT built. **The seven cases of Tau Alpha's sheet run as tests** (`tests/update_v075_cases.rs`: a real 0.7.1 card with each settings-file state updated to the real 0.7.5 with Omega's own install code; settings and bin byte-identical afterwards, nothing created under `Saves/`, category becomes `Media`; the wrong-size file is warned about, never rewritten, and deletable only with plan + verified backup; the manifest says what the sheet says) plus the release's own v2 `tau-packs.bin`; they read Tau Alpha's local `release/` (skipped when absent, so not in CI). The local test meter LISSAJOUS LOCAL is read in place (`tests/test_meter_lissajous.rs`: 8-row bin, SHA-256s as in 034, package vs pack vs pins, 10 preset files; skipped when absent). Not built: composing a bin, installing a package, copying presets (they wait for the composer). **Real finding:** the fifth shipped meter is `VU MASTER` in v0.7.5 but `MASTER VU` in the older build the bin vectors were composed with (same id): `SHIPPED_NAMES` uses VU Master.
**Platform category `Media Players` -> `Media` (Tau Alpha 030, A030/R-1; v0.7.5 ships the new text, an installed card keeps the old one until it updates):** nothing in Omega decides by the category text (`App.svelte`: "Nothing is decided by a platform's category any more"; the icon map already had both). Changed: `taxonomy::category_rank` ranks both spellings the same (5), the marketplace's Tau source fallback category is `Media`, `tests/tau_source_real.rs` accepts both, and the help text no longer quotes the old name. Fixture cards that say `Media Players` stay (they stand for an installed older card).
**Per-meter settings file: reader and the wrong-size warning built (owner, 2026-11-23; Tau Alpha 028 to 032, A029/R-1, A032):** `tau_core::meter_settings` reads `tau-meter-settings.bin` (`TMSF` v1, 8,192 bytes, two generations; serial-arithmetic `seq`; a newer version ignores the whole file) and is checked against Tau Alpha's 18 vectors copied to `testdata/meter_settings/` (every field of `expected.json`, every lookup; `tests/meter_settings.rs`, 5 tests; 6 unit tests). **Omega has no writer for this file and never creates one** (Tau Alpha 030 withdrew the seed: the Pocket makes the file itself) and never edits or overwrites one. The one write: a file that is **not 8,192 bytes** makes the Pocket stop at start ("Error in framework file id [11] size bad", 032, measured), so the Card page shows a warning for a Tau core's wrong-sized file (`SettingsFileWarning.svelte`, `meter_settings_scan`) and offers **Review → Delete the file**: `plan_delete` (the file must be exactly `Saves/<platform>/<Tau core folder>/tau-meter-settings.bin`; a file of the right size is BLOCKED), a confirmation token, a SHA-256-verified copy under the app's backup folder (outside the card), then the delete (`meter_settings_delete`, card-write lock). A difference reported to Tau Alpha: their Python `parse()` still returns the surviving bank's records for a newer-version file, while `expected.json` and 029 say none; Omega follows `expected.json`. 12 browser checks (`meter-settings-test.cjs`, mock only). Also fixed on the way: the builder's working folder (`builder::scratch`) was named by process id and the clock only, so two builds starting in the same microsecond (parallel tests on macOS) shared a folder and one failed with a broken zip; a process-wide counter is now part of the name. Not done: nothing reads the records into the UI yet (a "which meters have saved settings" view is optional, 028 A028/3 rule 3).
**Omega 0.6.0 could not install Tau v0.7.5 (found 2026-11-23, after Tau Alpha published it): FIXED in code, not yet released.** v0.7.5's `tau-compat.json` has `persist_layout` 2 and Omega 0.6.0 knew 1 (`OMEGA_PERSIST_LAYOUT`), so `requirements_unmet` said "v0.7.5 writes persisted settings in layout 2; this Tau Omega reads layout 1. Update Tau Omega first." (Tau's `min_omega` says 0.6.0, so the update bar offered it and the plan refused). Now: `persist_layout.rs` is a full mirror of layout 2 (field table, shipped-meter ids, layout 0 -> 2 and 1 -> 2 migrations with tuning re-keying, resume, `Layout::{Legacy, V1, V2, Newer}`), checked against the recopied golden vectors (38 + 32 + 31 + 48 cases) and the staged real captures; `OMEGA_PERSIST_LAYOUT` is 2; `CompatDoc` carries `packs_abi_minor`, `meter_settings_version` and the format's `bytes`; a pinned copy of the real v0.7.5 compat file (`testdata/compat/`, SHA-256 checked) must be accepted (`tests/compat_v075.rs`). Omega still never converts a settings file; the Settings viewer reads layouts 0, 1, 2 and says so. **Needs Omega 0.6.1 to reach users.**
**Meter bin v2 reader built (owner, 2026-11-22; Tau Alpha 027, A027/R-1):** `tau_core::meter_bin` (`crates/tau-core/src/meter_bin.rs`): read side only, no new dependency, pure bytes (builds for WebAssembly, with and without `serde`). A port of their `tools/meter_bin.py` in the same order of checks: `open_toc` (what the Pocket does at boot), `check_pack` (at selection), `parse` (full check, v1 bundles mapped for inspection), `availability`, `tuning_collisions`, `MeterBin::fallback()`, plain-word `BinError::plain()`. **Checked against all 32 vectors** copied to `testdata/meter_bin/` (README there; SHA-256s re-checked): same code and row for each, same boot code for the 28 that have one, rows field for field against their reference output for six files, ~7,500 mutated bins without a panic (`tests/meter_bin.rs`, 11 tests; 6 unit tests). **The finding in `to-alpha/025` (no fallback bit in any vector) was confirmed and fixed by Tau Alpha (their 028, A028/5):** vectors republished (33; `v2_no_fallback.bin` is new), recopied 2026-11-22 from their `5892f20f`. Refusal 20 NOFALLBACK is a firmware rule: `meter_bin::boot_check` = `open_toc` + that rule, while `parse` still accepts such bins as their `expected.json` says. All 33 agree (`to-alpha/026`, draft). Their 028 (save file `tau-meter-settings.bin`, 8,192 bytes, Omega only seeds it and may read it) is answered in 026: yes to vectors, we agree with its four rules. Not built: the composer, the guard, any UI, anything that writes. `packages/` of the vectors not copied yet. Their 028 (save file) is a draft in their repo: answer when sent.
**CI `engine` job failed on the 2026-11-14 push (`2a7c061`) and is fixed in the next commit:** the WebAssembly test runner looked for the test build in `target/wasm32-wasip1/debug/deps/`, but CI's current stable cargo puts it under `target/wasm32-wasip1/debug/build/tau-core/<hash>/out/` (the build step succeeded, the runner found nothing: "no tau-core test build found", exit 2). Not caused by the sheet or feedback changes (the four desktop jobs and `ui` passed). `tools/run-wasi-tests.mjs` now asks cargo for the executable (`--message-format=json`), which works in both layouts; `TAU_CORE_WASM` overrides. Verified locally (old layout) only; CI is the check for the new one.
**Feedback Worker written and tested, NOT deployed (owner, 2026-11-14):** `services/feedback-worker/` (its own Cloudflare Worker, separate from APW's `pocket-world-proxy`; its own R2 bucket and KV; no dependencies, `npm test` runs 9 tests against fakes). Takes the app's JSON, re-checks every rule, cleans the text (no mentions, raw HTML or outside pictures), stores attachments under random names, files the issue with labels it writes itself, limits per sender and per day, kill switch. Defaults chosen: zip allowed, markdown kept with links as words, one-year retention, fine-grained token limited to Issues on `Tau-Omega`, `workers.dev` address. **Deploy is the owner's step** (login, token paste, bucket, KV; commands and the token recipe in its README); test against a private repository first. Still to build: `feedback_send` / `feedback_open_issue` in Rust and flip `feedback_info.enabled` (`docs/FEEDBACK_SERVICE.md` section 7).
**Send feedback page built (owner, 2026-11-14, decision D-025, route: an owner-run Cloudflare Worker):** Tools & settings → Send feedback. Kind (wrong / idea / question) and area (11) become the issue's labels (set by the service, not the app), title and description with counters, up to 4 files 5 MB each 12 MB in all (png jpg gif webp txt log json zip; paste a picture into the description), optional version/system line and GitHub name, a plain "this will be public" note beside Send (no checkbox and no preview: the owner found both unneeded), then Send; thanks with the issue number and a link. The draft and files survive visiting other pages. **It cannot send yet:** `feedback_info` (Rust, `feedback_cmds.rs`) says `enabled: false`, so the page shows "Sending is not connected yet"; `feedback_send` and `feedback_open_issue` exist only in the dev mock. Rules and limits are in `ui/src/lib/feedback.ts` (11 checks), the page in 21 browser checks. **Scope of the rest (Worker, R2, token, rate limits, the Rust send, five open questions): `docs/FEEDBACK_SERVICE.md`.**
**Core sheet header reworked (owner, 2026-11-14):** the title with the **Install** button on its right (level with the title); under the title the developer's icon and name, then one line `category · maker · year` (the core id now only in Details; no label above the title); **Close** is a round X at the top right, kept in view while the sheet scrolls. The button and the review are now separate: `CoreInstall` has `buttonless`, `start()` and bindable `download`/`busy`, so the header button starts the download and the review appears under the header (the button is then disabled; a different core, channel or version starts clean). Dev channel: the header button is "Install a local build…". 86 marketplace checks; every other browser suite except `workbench` re-run (the sheet does not touch it).
**Gallery strip and lightbox in the core sheet (owner, 2026-11-14):** under the banner, a strip of up to 6 thumbnails of the pictures the repository's README shows; a click opens a lightbox (`Lightbox.svelte`: counter and caption, Previous/Next and Left/Right, Escape or a click outside closes only the lightbox, focus returns to the thumbnail). No pictures or no connection: no strip, no message. Found by `github_release::readme_pictures` (alt text becomes the caption) which now also accepts GitHub's newer `https://github.com/user-attachments/assets/<uuid>` addresses (no file extension; exact shape only; the bytes decide the type): the Tau Gallery README uses only those, so the old rule would have found nothing. `tau_net::marketplace::fetch_gallery` (README cached an hour, each picture a week, max 1.5 MiB each, only a real PNG/JPEG/GIF/WebP is kept); command `marketplace_gallery`. Not run against real GitHub yet (the browser suite uses the mock). Note: pictures are fetched with the same HTTPS client as everything else, which follows GitHub's redirect to its file host; only the first address is checked against the allowed list (as before for avatars).
**Marketplace core sheet redesigned (owner, 2026-11-14):** Install is the first thing in the sheet (a plain button, no heading or explanation; the Tau channel/build/version choices sit above it), then two tabs. **About** says what the core is (the repository's description from GitHub), the newest version, **downloads** (all release files, and the newest release), licence, a **real link** to the GitHub page (opened by the app from the catalog entry via `marketplace_open_repo`, plain `https://github.com/<owner>/<name>` only; no copy button), what's new in the newest release, sponsor and the AI declaration. **Details** holds requirements, the key-file note, own files, core id, category, maker, listed-by, topics and the earlier versions. New: `tau_core::repo_info` (parsing, 3 tests), `tau_net::marketplace::fetch_repo_details` (two GitHub API requests, cached an hour, either may fail alone; 1 test), commands `marketplace_repo_details` / `marketplace_open_repo`. No new dependency; the browser is opened with the system's `open` / `start` / `xdg-open`. Counts are "at least" when GitHub's first 100 releases were all there was. Not run against real GitHub yet (the dev mock answers in the browser suite; 68 marketplace checks). In 0.6.1. `cargo fmt` also reformatted two already-committed files (`core_package.rs`, `tau-wasm/src/lib.rs`): formatting only.
**Update notices only for streams the user has installed (owner, 2026-11-11):** the Tau update banner no longer says "Preview vX is also available. Installing it adds a separate core" to someone who only has Stable (it listed the newest release of every other stream). The per-core judgement (`release_check::evaluate_for_core`) no longer looks at other streams; `release_check::combine_checks` picks the first installed Tau core that has an Update and names the other *installed* cores that also have one, in their own words; a stream with no core on the card is never mentioned (tests: `a_stream_the_user_has_not_installed_is_never_mentioned`, `several_installed_streams_are_each_reported_by_their_own_update_and_nothing_else`). Omega's own channel choice (Settings) is a different feature and unchanged. **In 0.6.1, not in the published 0.6.0.**
**Tau Alpha 016 (2026-11-11): the scan crashed on WebAssembly (threads) and is fixed.** `tau-core-wasm-1` compiled for WASI but `scan_dir` aborted when run there. Fixed with one sequential path when the scan has one thread (`scan_threads()` is 1 on WASI; `par_map` and the tag reader run in order and start no thread); the tests `scan::reader_tests` run in Node's WASI host (`tools/run-wasi-tests.mjs`), locally and in CI job `engine` (we checked they fail with the bug and pass without). 620 tests pass both ways. New tag `tau-core-wasm-2` is **published** (on `dc34910`); replies `to-alpha/018`, `019`. **CI is green on `8fb57fd`** (all five jobs, including `engine`, which runs the WebAssembly tests in Node, and `ui`). Also on the same day: CI job `ui` failed on both pushes (and on a re-run) because `playwright install --with-deps` could not resolve Ubuntu's package servers (a network failure on the runner, hours long); pinning the job to `ubuntu-24.04` did NOT help (same errors, so it was not the image: the last green run, 2026-11-08, was already on 26.04). That run's `--with-deps` had installed only nine font packages, so the install step no longer uses `--with-deps` and needs no apt; seen green on `8fb57fd`. Known: `process::id()`/`temp_dir()` panic on WASI in code the plugin does not call (018 F-1).
**`tau-core` now builds for WebAssembly and on its own (2026-11-11, owner's yes, D-023; Tau Alpha 015):** Tau Alpha's Pocket Sync plugin for TAU (their own MIT repository, WebAssembly) will use `tau-core` by git tag, so it and Omega share one index builder. Done in `8592d08`: disk-space questions go through `storage` and answer "unsupported" on WASI (`fs4` only on computers); `serde` is a plain dependency (derive macros stay behind the feature), which also fixed `tau-core` not building alone; serde-only code gated; CI job `engine` keeps the four builds (computer and `wasm32-wasip1`, with and without `serde`). Tag `tau-core-wasm-1` is **published** (2026-11-11, on `8592d08`, an ancestor of `main`; the first push of `main` was rejected because the owner had edited the README on GitHub, so it was merged, not rebased, to keep the tag on `main`). The new CI job `engine` passed on the tag and on `main`. Replies: `to-alpha/016`, `017`. Tags are `tau-core-wasm-N`, never `v*`. Not proven: running under a WASI host (only `cargo check`).
**Tau Alpha published TAU v0.7.0 (2026-11-08, their message 014)** after Omega 0.6.0, as agreed: two cores (`alfatreze.TAU` normal build, `alfatreze.TAU Diagnostics`), `min_omega` 0.6.0, `persist_layout` 1, `packs_abi` 1, 51 factory presets and `tau-packs.bin` in each zip, no name sidecar files in any zip; its lab drop is the one Omega 0.6.0 already installs (`2db91494`). **Nothing is due from Omega.** They have not run the release package on a Pocket as a package (owner waived it, their D-T17). **Next worth doing:** a read-only plan of the real v0.7.0 zips against `Pock` (no write) to prove Omega 0.6.0 accepts the real release, then, with a yes, an install on a real card.
**v0.6.0 is PUBLISHED (2026-11-08)** from tag `v0.6.0` on `05dec73` (CI green on all four jobs before tagging; Release workflow built all four platforms; the draft's 14 files matched `SHA256SUMS.txt` and GitHub's checksums; the notes are `docs/RELEASE_NOTES_0.6.0.md`, also the release description). `releases/latest/download/latest.json` serves 0.6.0. Dev builds now lead to 0.6.1 (`releases/dev-builds/TARGET`). Tau Alpha's v0.7.0 may publish now. **Not yet checked:** an in-app update from 0.5.2 to 0.6.0 on a real install, and the Meter Lab on a machine other than the owner's Mac.
**Drop `pre-0.7.0-2db91494` pinned and installed (2026-11-08, Tau Alpha message 013):** `tau-lab-info` and `tau-lab-cost` now send the same `class` (no class = 2), answering our 015 F-1; still contract 1; nothing in Omega changed. All 22 browser suites passed on the contract 1 build before this pin; the lab, presets and cost suites pass on it.
**Lab embed contract 1 wired (Tau Alpha message 012, the same day as our 014):** the new drop `pre-0.7.0-d8633caa` is pinned and installed; the preview no longer needs a stylesheet or a bridge script (both deleted): Omega turns embed mode on and uses `tau-lab-option(s)`, `tau-lab-size`, `tau-lab-cost`, `tau-lab-info` as data (`RealMeterLab.svelte`, `costInfo.ts`; the old text parser is gone). Consequences: Layered Wave's boundary strip is hidden by the lab, the options per meter come from the lab's `applies_to` (nothing hard-coded), and the Pocket's meter list has **seven rows** (Winamp Bars is row 0; the eight was only the pack memory), so the Meters on the Pocket preview now says "N of 7 rows used". Tau Alpha's Q-2 (the P1 key for a user-chosen `tau-packs.bin`) is still open, so that page stays design-only. Suites: `meter-lab` 31 checks, `meter-presets` 47, `cost-info` 12.
**Budget bar fixed (owner: out of sync, slow):** it showed the lab's 120-frame figures (about 3 s behind a change) polled once a second, and rescaled itself to the latest worst frame so its marks moved. Now the bridge reports the last second of frames every other frame (about 19 times a second) as one snapshot, the scale is fixed by the allowance alone (the bar ends at 1.25 x the allowance), the numbers clear when the meter changes, and all parts glide together; measured 0.2 to 0.5 s to react to a change of setting.
**Processing budget bar (owner request):** under the preview, the worst frame's drawing commands against what the meter's cost class allows (the lab's own rule), green under the allowance with "Under by N (P %)", a red stretch beyond it with "Over by N (P %)"; maths and parsing in `ui/src/lib/meters/costInfo.ts` (`parseBudget`, `budgetView`, tested in `cost-info-test.cjs`, now first in `run-all.sh`), component `BudgetBar.svelte`. The lab text is read about once a second while the preview is ready.
**Meter Lab, second pass (owner feedback, same day):** the controls are three tabs (Settings with a previous/next preset bar, Presets with the list and the on-the-Pocket ticks, Common with the preview options drawn natively), a Small view / Full screen toggle sits above the preview, the preview is cropped to exactly the meter's band and never scaled (a fractional scale made the bars glitch), the frame fits the meter and never scrolls, the lab's detail area is a labelled right-aligned table in its own panel (parser `ui/src/lib/meters/costInfo.ts`, test `cost-info-test.cjs`), and **Meters on the Pocket** is a design preview only (all controls off; it waits for Tau Alpha's P1 contract, Q-018). Layout bugs fixed: the details panel no longer stretches its column, DEFAULT is not pinned over the list, content clears the floating help button. A host-side bridge script reads and sets the lab's controls (see `vendor/tau-lab/README.md`, with the asks for Tau Alpha).
**Meter Lab redesign (owner feedback, 2026-11-07):** one workspace instead of a lab page plus an editor: meter chips on top (the only meter choice), the preview beside the presets and parameters, the lab's own Meter list and parameter list hidden by a host-side stylesheet (the drop stays verbatim; asked of Tau Alpha: a native embed mode), a bounded filterable preset list for up to 127 presets with arrow keys, an "on the Pocket" tick per preset with counts and bulk actions, clearer factory actions ("Add missing factory presets (n)"; "Start over with the factory presets…" behind More and a confirmation), plain wording throughout, container-based layout that stacks when narrow. Suites: `meter-presets` 41 checks, `meter-lab` 14; the other suites were not rerun after this change.
**Provenance check built:** the Meter Lab compares the hash of every module the lab compiled with the pinned drop's `MANIFEST.json` (all 8 module hashes of `pre-0.7.0-bfe351d4` match, including the timed Layered Wave variant) and shows the compiler and source count for the edited meter; `tools/pin-tau-lab.sh` installs the manifest; a tampered manifest is caught by name (`meter-lab-test`, 11 checks).
**Names and sidecar run on a Pocket (owner, DEV 219):** `NAMES STATE 1`, `NAMES ERR 0` for a card Omega wrote; one defect found on the real exFAT card (play order used a decomposed name) and fixed (`9ad5e82`), plus the refresh now rebuilds a stale index (`d350d17`). Notes: `docs/REAL_CARD_NAMES_TEST.md`. The test folder `Omega Name Test/` is still on `Pock`.
**Real-card preset test finished (owner on `Pock`):** step 6 removed the chosen preset and the Pocket showed DEFAULT; step 7 restored the factory set, verified 51/51 against the snapshot (details in `docs/FIRMWARE_SYNC.md`).
**Later the same day:** Tau Alpha messages 009 and 010 read; the new lab drop `pre-0.7.0-d6d43725` (O007/R-025) is **pinned** (`vendor/tau-lab/`, page and `lab-data.json` installed; its registry equals the one the editor already used, 19 meters), `tau-names`/`tau-names-manifest` are checked by the card check, reply `to-alpha/011` confirms the lab message shape (`tau-lab-set`, `tau-lab-ready`, `tau-lab-applied`). **Then drop `pre-0.7.0-bfe351d4` (with the host handler) was pinned and wired:** the editor drives the lab by `tau-lab-set`; the page is given to its sandboxed frame as `srcdoc`; status line shows module count, hash and clamped/ignored keys (`meter-lab-test` 8 checks, `meter-presets-test` 34). Not built: comparing module hashes with `MANIFEST.json`. Reply `to-alpha/012`. **Open:** a Pocket test with a card Omega wrote (propose on `CARDWRITE`); the preset step 6 and 7 on `Pock` are still waiting for the owner's yes (below); R-025 lab drop.

## LATEST (2026-11-07, earlier): meter preset files, persist layout v2, preset editor; Omega 0.6.0 will include the editor and the new lab (owner)
**Decisions (owner, 2026-11-07).** 0.6.0 includes preset editing and the new lab with the WebAssembly meters (Tau Alpha main `696ff9ad`: every meter has a module). Seed rule is **per meter folder** (an install never writes files of a meter that already has an `index.tpi`). The real-card test was approved to be *planned*; it has not run.
**Built (local commits, NOT pushed; `main` is ahead of `origin/main`):** `tau_core::preset_files` (key hash, `index.tpi`/`p<id>.tpr`, factory import; **51 real files regenerated byte for byte**), `preset_install` (plan, backup outside the card, presets first/index last, rollback, recovery), `persist_layout` v2 (7 positions + 7 preset ids, golden vectors re-pinned `4c610d63`), `package::kept_for_user` (B-982 seed rule), `card_tidy` (eject sweeps `._*` and `.DS_Store`), pack descriptor lookup (`meter_packs::slot_ids`) so Settings names the chosen preset, CLI `meter-presets-show/plan/install`, host commands, `MeterPresets.svelte` (30-check browser suite `meter-presets-test.cjs`), interop message 007 (R-025 new lab drop, Q-026, Q-027). Full log with evidence labels: `docs/FIRMWARE_SYNC.md` ("Meter presets as files...").
**Open before 0.6.0 can ship.** (1) **R-025**: the new lab drop (`meter_lab.html`, `lab-data.json`, every `*_wasm.js` with SHA-256); until then the editor works only on the dev server (it falls back to the real fixture in `testdata/preset_files/`) and the lab preview of a preset is not wired (no page API known). (2) The real-card test `docs/REAL_CARD_PRESETS_TEST.md` (snapshot taken: `Tau Alpha/work/omega-card-backups/20261107-015302-presets`; the write needs the owner's yes). (3) Slot -> meter lookup confirmation (Q-027), seed rule confirmation (Q-026). (4) Version bump, notes, CI (Windows) and the 0.6.0 release; `min_omega` 0.6.0 stays and v0.7.0 must not publish first.

## NOTE 2026-10-26: two test cards, `Pock` and `CARDWRITE`
`Pock` is the owner's main Pocket card again (snapshot first, it holds real cores and music); `CARDWRITE` stays as the scratch card for memory-write and occasional tests and for using several cards in tandem. Real-card tests and the rule in `CLAUDE.md` accept exactly these two names; every write still needs a shown plan, a clear yes and backups outside the card.

## LATEST (2026-10-16, end of session): v0.5.0 PUBLISHED; branch `cores-section` carries 0.5.1 work (17 commits NOT pushed; `main` is behind it by 7 and a fast-forward would do)
**State.** v0.5.0 is published (https://github.com/alfatreze/Tau-Omega/releases/tag/v0.5.0, all installers, updater files, notes). `main` = `origin/main` at `b4d2793` plus one local docs commit (`f9d0978`, release history). `cores-section` (worktree `../tau-omega-cores`) holds everything after: playlists, update channels, Library footer and dragging, dev builds 0.5.1-dev.N. Last dev build: `releases/dev-builds/0.5.1-dev.2` (filed and open). Nothing has been pushed since `cores-section` alpha.20.
**Built since 0.5.0 (all tested in the browser mock and the Rust suites, none on a Pocket):**
- **Named playlists** (`crates/tau-core/src/changes.rs`: `PlaylistAssign`, `check_playlists`, `apply_assigns`; UI `PlaylistPicker.svelte`, "Add to playlist…" in the Library for albums on the computer and on the card). Playlist-only cores (HarpMudd) get per-playlist limits (256 tracks, 12 KB), default `playlist.m3u`, and `playlists.m3u` (assumed one file name per line: UNCHECKED on a Pocket). The old "one playlist of every track" behaviour is gone.
- **Update channels** (`src-tauri/src/omega_update.rs`, Settings > Tau Omega updates): Stable (published releases), Preview (published pre-releases `vX.Y.Z-preview.N`, feed = rolling `preview-channel` release made by `tools/publish_preview.sh`), Dev (local `-dev.N` builds, no feed), Automatic follows the build. A different channel from the running build offers a switch even to a lower version. The Release workflow handles preview tags (version from the tag, NSIS only on Windows, draft pre-release). The preview path has never been run for real. `releases/dev-builds/TARGET` is 0.5.1.
- **Library:** short footer, two properly laid out buttons, albums dragged with the POINTER (not HTML5 drag and drop: the app window's file drop takes over the browser's own on some systems; unconfirmed in the real app). Faster loading (local and network libraries cached by path, saved list shown at once, parallel reads, listing scan without details). Skip silence is on by default (`tau-skip.bin` per album, TSK1, Alpha's `SKIP_SILENCE_SPEC.md`). Storage bar = selected core vs other cores vs other data. Side menu fixed header, overlay scroll thumbs capped at 96 px. No typed card-name confirm by default (opt-in switch under developer tools). Cores list refreshes after any install. Installing the same plan again no longer fails (old backup moved aside).
**2026-10-16 (merge prep):** the flaky `generic_core.rs` is fixed (cause: `scratch()` named folders by pid and clock only, and the macOS clock ticks in microseconds, so parallel tests shared "card"/"bk" folders; a counter now makes them unique; 3 of 60 failures under load before, 0 of 150 after). Added tests: `par_map` order and exactly-once, library ledger keyed by path. Clippy and `cargo test --workspace` clean on macOS. Still open: CI on GitHub (needs a push), then `git merge --ff-only cores-section` in `../Tau Omega`.
**To merge `cores-section` into `main`:** (1) push it and get CI green (the last branch run is red on Windows from before the two Windows test fixes now on `main`; my new tests were only run on macOS); (2) the flaky `crates/tau-core/tests/generic_core.rs` (failed in two full runs, never alone, 12 later runs clean, cause unknown); (3) try drag, footer and the channel switch in the real app; (4) missing tests: the parallel scan, the library ledger keyed by path; (5) docs (done in this handoff and `docs/RELEASE_NOTES_0.5.1.md`). Then `git merge --ff-only cores-section` in `../Tau Omega` and push on the owner's word.
**Not done / pending.** Real-card pass `docs/REAL_CARD_PASS.md` (only reading, disable/enable and `tau-skip.bin` tables were run on CARDWRITE; CARDWRITE was ejected at the end); the HarpMudd core on a Pocket (does it list named playlists); updater 0.4.2 to 0.5.0 in the real app; a real preview tag through the workflow; the owner's UX/UI-only stage (they will list minor defects once they define it); Windows/Linux card handling; installer signing (parked).
**How to work.** Test build: `tools/dev-build.sh` (about 20 min; files `releases/dev-builds/0.5.1-dev.N`, then `open` it and commit its BUILD.txt). All browser suites: `cd ui && (npm run dev &) && sleep 4 && bash scripts/run-all.sh` (workbench alone about 7 min; stop vite with `pkill -f vite`). Rust: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `(cd src-tauri && cargo clippy --all-targets -- -D warnings)`, `cargo test --workspace`. Card tools: `target/debug/tau cores|core-health|core-disable|core-enable <card>` (read-only unless a plan is confirmed). Do not use bare `sed -i` on macOS (needs `''`).

## LATEST (2026-10-15, later): Cores section built on branch `cores-section` (worktree `../tau-omega-cores`, based on `marketplace`, NOT pushed, NOT merged)
Spec `docs/CORES_SECTION_SPEC.md`, roadmap 1g. Owner asked for a Cores menu section (platform tree, expandable; per-core details panel; tabs Files/Saves/Screenshots/Settings; drag and drop into Files) and said to do all the work and that they would test. **Facts learned from a real card (read-only):** assets are `Assets/<platform>/common` or `/<core>`; saves `Saves/<platform>/common|<core>`; save states `Memories/Save States/<core>/<stamp>_USR_<hash>_<game>.sta`; screenshots are one flat folder but each file ends with a 600-byte block naming the core (exact attribution; see CORES_SECTION_SPEC 2); settings `Settings/<core>/{Interact,Input,Video}/_core/*_persist.json` decoded with the core's `interact.json`; Pocket Sync backup zips live in `Saves/`. **Built and tested:** engine, host commands, CLI, UI, 43 browser checks (CI), 412 Rust tests. **For the owner to test:** the test build `0.5.0-alpha.4` (native drag and drop onto the Files tab, Add files.../Add folder..., the Cores tree on a real card; a real add only on CARDWRITE). **Next:** merge order `marketplace` then `cores-section`, then a file parser, then delete/export of saves and screenshots.

## 2026-10-15 (earlier): core marketplace and updater built on branch `marketplace` (worktree `../tau-omega-marketplace`, commits `88880b7`..M6, NOT pushed, NOT merged)
Spec `docs/MARKETPLACE_SPEC.md` (read its **correction block first**: the engine was switched from API v1 to **v3** after the owner pointed at the library website; v3 has direct download addresses, compatibility and all releases), decision D-016, roadmap 1f. Milestones M0-M6 done plus the v3 switch and art (icons lazily in the list, banner in the detail sheet). **Real-card run (CARDWRITE, owner-approved):** Arduboy 0.9.0 downloaded with `tau core-download`, planned as `same_build`, installed and undone with `tau update-undo` twice, card identical to the before-snapshot; it exposed that the install path assumed Tau's firmware files (fixed: `NotApplicable` pairing, version verdicts, slot-id and user-file warnings). **To do next:** (1) review and merge the branch (squash or keep commits, owner's call); (2) DONE 2026-10-15: fresh install, update, downgrade and undo of HarpMudd.Berzerk on CARDWRITE (see the spec); (3) the Playwright behaviour script `ui/scripts/marketplace-test.cjs` is written, passes locally (23 checks) and is wired into CI but NOT yet seen to run on GitHub (global `npm install -g` failed on permissions here; Playwright lives in `~/.tau-tools`); (4) done: artwork; (5) Tau cores in the Marketplace via a shared approach. `ui/node_modules` in that worktree is a local symlink to this repo's, excluded from git. Owner decisions: all catalog cores shown; no-checksum releases allowed with a notice; no GitHub token; Tau cores skipped for now; artwork wanted, fetched only on release change.

## LATEST (2026-10-14, later): v0.4.2 PUBLISHED, updater proven (main at 1c12fab)
**State.** CI was red on Windows only (an unused `home` variable in `ledger_host.rs`); fixed, green on all four jobs. A converted-album test on the Pocket was run with the Ghost in the Shell FLACs (12 tracks, already 44.1 kHz/16-bit, so copied not converted): album, cover (TIM1 100 ms), ReplayGain TRACK and playback all fine on CARDWRITE; one underrun seen. **v0.4.2 is published** (https://github.com/alfatreze/Tau-Omega/releases/tag/v0.4.2, latest; 12 assets checked against `SHA256SUMS.txt`, `latest.json` serves 0.4.2 for four platforms). **The in-app updater worked end to end on macOS**: 0.4.1 offered and installed 0.4.2 quickly with no issues. Tau Omega now has its own `CLAUDE.md` (rules only; Tau Alpha's is being cleaned up by another session, leave it).
**Decisions.** Installer signing is parked (owner: "no signing for a while"; `docs/RELEASING.md` has the steps). Push only on "push".
**Not tested.** A real conversion on a Pocket (needs a hi-res FLAC, WAV or M4A; the test album needed none); Windows and Linux in-app updates; the Windows LAME download run on a real Windows machine (CI only compiles it).
**Next ideas.** Convert-test album (e.g. 96 kHz FLAC and M4A copies in a scratch folder), Opus/WMA reading, converted-file covers above lame's size limit, `tau update-check` (needs `ureq` in `tau-cli`, ask first). CARDWRITE is ejected.

## 2026-10-14, end of session: sync alignment, conversion and ReplayGain (PUSHED, main at 802482c; CI run 38640536869 was still running at hand-over: check it first, Windows is the job to watch)
Read `docs/SYNC_ALIGNMENT_2026-10-14.md` (review, owner decisions, what is built) and `docs/CONVERSION_AND_REPLAYGAIN.md` (user-level rules). Built: cover files always (from a folder image, embedded art or any album image; `tau covers-plan/covers`; Library health button for existing albums), embedding off; the index track details section (TDET) written by every index rebuild (byte-identical to tau-alpha's reference, 18-file golden set + full-index test); Problems for will-not-play files and incomplete ReplayGain; new crate `tau-audio` (symphonia, rubato, flacenc, ebur128, lame as an external process) with `tau_core::convert` and `sync/transform.rs`; Settings > Syncing music; review lines; CLI `--no-convert --replaygain --convert-mode ...`; source libraries list convertible files. Checks: converted FLACs decode bit-exact in tau-alpha's `tools/flac_verify.py`; 1/10/19 kHz tones resample at -139 dB error. Also done after that: the CLI shares the app's card ledger (`tau_core::ledger_host`, `TAU_OMEGA_CACHE_DIR`), and Windows LAME is a pinned Rarewares download (checksum-verified, same zip as winget `LAME.LAME`/Scoop; the unpack is tested on the real zip, the Windows run is not). Needs the owner: a real Pocket listen of a converted album. Next ideas: cut a 0.4.2 (conversion is the headline; also tests the in-app updater), installer signing credentials, Opus/WMA reading, converted-file covers above lame's size limit. `testdata/gen_golden.py` keeps the committed fixture index while the GitHub Tau Alpha main has no `tau_details.py` (CI clones it). Found in Tau (reported only): `tau_details.pack` crashes on a ReplayGain peak >= 2.0.

## START HERE (2026-10-10, end of session): fresh-session handoff

**Read `ROADMAP.md` first** (the one ordered list; items 2, 3, 4 and 5 are marked done there with dates), then this block; the dated sections below are history.

**Scope rules (owner):** Tau Omega work only; `../tau-alpha` is read-only (read it for facts, never edit, commit or reset there); plan a Tau feature only once it is on Tau Alpha `main`; card writes only after a shown plan and approval, on `CARDWRITE` only (never the owner's `Pock`); new dependencies are flagged first. **Always file the latest version to test in `releases/`** (rule 4 in ROADMAP section 3).

**State.** **Tau Omega v0.4.1 is PUBLISHED** (2026-10-10, https://github.com/alfatreze/Tau-Omega/releases/tag/v0.4.1, marked latest): 14 assets (dmg x2, NSIS exe + msi, AppImage + deb, updater bundles + `.sig`, `latest.json`, `SHA256SUMS.txt`), built by CI from tag `v0.4.1`, which includes the unified page layout. `releases/latest/download/latest.json` serves 0.4.1. The earlier `v0.4.0` draft and tag were never public and were deleted. `main` = `origin/main` (CI green on all jobs). Local copies for testing: `releases/v0.4.1/*.dmg` and `releases/dev-builds/0.4.0-alpha.9/`; `releases/dev-builds/TARGET` is now `0.5.0`.

**Done this session (all committed; roadmap marks them):**
- **Pixel-grid decoder** (`tau_core::tpg`, TPG1/TPG2, modes L and R): byte-identical to the QR record on six real 2026-10-04 captures; `taud::read_screenshot_report` reads either view; used by the QR viewer and Send diagnostics. **Tags 23-27** decoded (heap, load, load2, Info rows, now playing; 23-25 only on a hand-built record, no real capture yet). Settings viewer: id 16 = Halcyon EQ preset, id 28 unpacks polarity and ReplayGain.
- **Halcyon `PRST`** (`tau_core::halcyon`, `assets::AssetsEdit`/`pack_assets_edit`/`plan_install_edit`/`execute_install_edit`, `HalcyonView.svelte`, `asset_cmds.rs`): byte-identical to Tau's `tools/halcyon_assets.py` (fixtures in `testdata/halcyon/`), APO/AutoEQ importer, response curve, reviewed install. **Proven on a Pocket** (CARDWRITE + TAU Preview preview.1: both test presets loaded, curve changes shape; a raw preset leaves the sliders unchanged by firmware design).
- **Hardening:** clippy `--all-targets -D warnings` clean; CI was red on Windows only (four path-separator assumptions in tests) and is now green; the browser-suite step is proven. **File splits** (no behaviour change, 298 `tau-core` tests identical each step): tests to `tests.rs`; `assets` -> theme/install; `sync` -> plan/execute/sources/recovery/verified_copy; `update` -> assess/check; `lib` -> error/card/scan/build/index_read/tags; `src-tauri/main.rs` -> asset/diag/playlist/package/library command modules (89-entry handler list unchanged).
- **`tau` CLI parity** (`--json` everywhere): `report-code`, `screenshots`, `settings`, `package-inspect/-plan/-install`, `library-health`, `library-refresh-plan/-refresh`, `halcyon-import/-show`, `remove-plan/remove`, `update-plan/update`, `changes-plan/changes`, `theme-check/-show`, `assets-plan/-install`, `diag`; errors as JSON on stderr; every write is plan, then `--confirm <plan-id> --yes`, backups outside the card. `serde` and `serde_json` added to `tau-cli`. **Not a verb:** the GitHub update check (needs an HTTPS client in `tau-cli`; owner not asked yet).
- **Installers and updater:** `tauri.conf.json` bundles (dmg, nsis, msi, appimage, deb), `.github/workflows/release.yml` (tag `v*` or manual; builds all four platforms, signs the updater bundles, makes `latest.json` with `tools/make_latest_json.py`, attaches everything to a DRAFT release), icon set generated (Windows needs `icon.ico`), `macos-15-intel` runner. **Self-updater** (`tauri-plugin-updater`, +29 crates, about +0.3 MiB): `omega_update.rs`, start-up bar and a Settings card, refuses during a card write. **Update-signing key:** private key at `~/.tauri/tau-omega-updater.key` (no password), **backup in `secrets/` at the project root (git-ignored)**, set as the GitHub Actions secret `TAURI_SIGNING_PRIVATE_KEY`; the owner was asked to also copy it off this Mac. Details and the publishing rules: `docs/RELEASING.md`.
- **Page layout:** every screen now has one frame (eyebrow, 26px title, quiet lede, 24px/40px padding, like the Library); Appearance, Halcyon EQ and Send diagnostics use the shared header; titles equal the nav labels; one h1 per page.

**Next, in order:** (1) the owner's local test of v0.4.1 (installer on this Mac, Halcyon page, report codes, layout); (2) a first real in-app update: 0.4.1 is the first version with the updater, so cut a 0.4.2 (any small change), publish it, and confirm 0.4.1 offers and installs it; (3) installer signing needs the owner's credentials: an Apple Developer ID certificate (`APPLE_*` secrets, `RELEASING.md`) and a Windows certificate or signing service (not wired); (4) optional: `tau update-check` (needs `ureq` in `tau-cli`, ask first), splitting `workbench.rs`/`install_exec.rs`/`App.svelte`, the roadmap "Later" list (Pocket Sync adoption, watch mode, smart playlists, loudness tags, localisation).

**Open, needs the owner or a device:** a real Pocket boot test of a core installed by Omega in the new layout (the Halcyon proof used TAU Preview installed by Omega on CARDWRITE and booted fine); real captures for report tags 15, 17, 18 and 23-25; the card-speed benchmark; the Windows/Linux card write-lock and eject passes; whether the Spotlight marker takes effect.

**Card state (CARDWRITE, unmounted):** `alfatreze.TAU` (stable alpha.4 zip, old EQ), `alfatreze.TAU Preview` (preview.1, Halcyon), the Test Album synced into `Assets/tau/common` with its library index, `tau-assets.bin` holding two test presets (`OMEGA CTRL`, `OMEGA APO`), plus the other stream's `alfatreze.CARDWRITE02` and root `Test Album` (their `._` stubs were deleted by mistake once; metadata only). Backups and journals: `~/Downloads/cardwrite-backup-20261010/`. Gated real-card tests: `tests/real_card_e.rs`, `real_card_halcyon.rs`, the `real_card_install_run` in `install_exec` (all `#[ignore]`, refuse any volume not named CARDWRITE).

**Previous START HERE block (2026-10-10 morning, kept for history):**

**Read `ROADMAP.md` first** (the one ordered list), then this block; the dated sections below are detail only.

**Scope rule unchanged (owner):** Tau Omega work only; `../tau-alpha` is read-only (never edit, commit or reset there; read it for facts); plan a Tau feature only once it is on Tau Alpha `main`. Tau's release format is fixed: Omega adapts, nothing is asked of Tau.

**State.** One worktree, `Tau Omega/`, branch `main`, pushed and clean (head `5527cd3`). 269 Rust tests, svelte-check 0 errors, fmt clean; `cargo clippy --all-targets -D warnings` still has 12 pre-existing errors (sync.rs, icon.rs, install_exec.rs, workbench.rs; newer toolchain lints), none in recent files.

**Done this stretch (roadmap 1, install and update paths, all pushed):** install plan and executor with verified backup and rollback; GitHub update check (`ureq`, automatic check, never an automatic update); update from a zip; Refresh library; Spotlight marker setting; post-install check; **adaptation to Tau's new release system (steps A-E, `docs/RELEASE_SYSTEM_IMPACT_2026-10-08.md`)**: per-core media platform, shared-platform removal, bounded obsolete deletes, channel-aware update check and manifest-driven zip choice, feature pairing and persist names, settings migration for replaced cores, uninstall that keeps library and music. Proven on the real `CARDWRITE` card (install, both removals, migration, card restored byte-identical) and against the real `v0.6.0-preview.1` release (installs, every check passes, offered to the right channel). Real-card harness: `crates/tau-core/tests/real_card_e.rs`; real-release test: `tests/real_release.rs` (`TAU_REAL_RELEASE_DIR`, Tau's `release/` folder).

**2026-10-10 later:** pixel-grid decoder (TPG1/2), tags 23-27, Halcyon PRST writer/importer/page, clippy all-targets clean and CI green on all four jobs; Halcyon presets proven on a Pocket (CARDWRITE holds alfatreze.TAU alpha.4, TAU Preview preview.1, Test Album library, two test presets). The sections below say "next" for items now done: see ROADMAP.md.

**Next, in order:** (1) **read the pixel-grid report codes** (roadmap item 2): Rust decoder for both grid layouts (reference `tools/decode_tau_suite.py --grid shot.png --table` and `docs/features/BARCODE_STUDY.md` in tau-alpha, read-only), verified against real captures (`testdata/screenshots/20261004_*.png`; copy new ones from the card with provenance), plug into the QR viewer and Send diagnostics, then tags 23-27 and persist id 16 / polarity / ReplayGain bits in the settings viewer; (2) Halcyon `PRST` writer and APO/AutoEQ importer; (3) hardening (CI browser step, card speed numbers, Windows/Linux).

**Open, needs the owner or a device:** a Pocket boot test of a core installed by Omega in the new layout (TAU Preview smoke test passed in Tau's own session); a real Tau release whose manifest carries `replaces` (v0.6.0-preview.1 has none, so that path is only tested on constructed manifests); whether the Spotlight marker takes effect (mdutil still reported indexing); without a manifest, keep-media leaves the old-layout `tau.rom`/`tau-cold.bin`/`tau-loading.bin` in `common/`.

**Card rules that bit this stretch:** CARDWRITE (`/Volumes/CARDWRITE`) is a spare card that also holds Tau's SD-write research (`alfatreze.CARDWRITE02`, platform `cardwrite`, `Test Album`): never touch those, take a snapshot first, restore the five `System/*.bin` caches from the backup after an install test, remove `._` stubs, eject. Never use the owner's Pocket card (`Pock`) for tests. Real-card tests are `#[ignore]`d and refuse any volume not named `CARDWRITE`.

**Previous START HERE block (2026-10-08, kept for history):**

### (superseded) START HERE (2026-10-08)

**Read `ROADMAP.md` (repo root) next: it is the one ordered list of Omega work.** Then this block, then the dated sections below only for detail.

**Scope rule (owner, 2026-10-08): Tau Omega work only.** The Tau Alpha repository (`../tau-alpha`) is **read-only** from here: never edit, commit or reset there; read it for integration facts. A Tau Alpha
feature is planned in Omega **only once it is on Tau Alpha `main`** (not a branch, worktree or design doc): meter packs, the RAM diet and 720p output are therefore not planned yet. (On 2026-10-08 a roadmap was first
written into the tau-alpha repo by mistake; it was reverted with a hard reset to `origin/main`, nothing lost, and the roadmap rewritten here.)

**Repo state.** One worktree, `Tau Omega/` (branch `main`, pushed, clean). The old `Tau Omega-integration/` worktree and its branches were merged and removed on 2026-10-08. Older work is kept as tags on origin
(`archive/main-2026-10-02`, `archive/integration-workbench-base-2026-10-03`, `archive/local-main-2026-10-02`, `archive/ci-fix-and-add-ui-check`, `archive/omega-cards-meters-firmware`, `archive/claude-exciting-bell`,
`archive/claude-jolly-meitner`) and in a full bundle at `~/Downloads/tau-omega-repo-backup-2026-10-08.bundle`. Remaining remote branches (old, archived, deletion optional): `claude/exciting-bell-emz8il`,
`claude/jolly-meitner-jwdzwx`, `omega-cards-meters-firmware`. Newest test build: `releases/dev-builds/0.4.0-alpha.8/Tau Omega.app` (built from `main` at `94c9687`, opened by the owner for a first look; app bundles are
untracked, only `BUILD.txt` and `SHA256SUMS.txt` are committed). Use a single worktree per task from now on (`git worktree add`), never switch the branch of a shared one.

**Built and verified this stretch (all on `main`):** the verification ledger (scan cache, provenance, canary, "Forget" menu item); "Preparing sync" status the instant Start sync is pressed; Appearance editor and **theme file install to a card
(real write on `tau_dev_67`, loaded on a Pocket, `Info > THEME FILE` = `1 LOADED`)**; the AppleDouble `._*` sweep after sync, core move, workbench and theme install (real-card checked); Send diagnostics (read, summary, zip, no track names);
QR tags 16, 19-22 decoded from real captures plus the BLIT TEST profile and Cold frame test name; CI fmt/clippy green locally; roadmap, architecture and safety docs refreshed (`SAFETY_RULES` 14-19). 161 Rust tests, 174 browser checks, clippy and fmt clean.

**Next, in order (details in `ROADMAP.md`):** (1) **install and update paths** (owner's top item: first install onto a Pocket card that has other cores but no Tau; update from GitHub, opt-in; update from a zip; "Refresh library" for files copied by hand), with a shared
post-install check; (2) **read the pixel-grid report codes** (Tau Alpha main's default report view; Omega decodes QR only; real fixtures are in `testdata/screenshots/20261004_*.png`, format in tau-alpha `tools/tpg.py` and `docs/features/BARCODE_STUDY.md`);
(3) `tau-assets.bin` read-modify-write plus the Halcyon `PRST` writer and APO/AutoEQ importer; (4) hardening. Owner decisions still open: update check button-only or also at launch; compatibility table inside Omega or fetched; automatic library re-verify after an update;
the HTTPS client for the GitHub check (recommend `ureq`; measure and flag its cost before adding any dependency).

**Roadmap item 1 progress (2026-10-08).** Engine pieces built and tested on real release zips, no card written: `tau_core::update` (`assess_update`: new install / same build / update / same-date-different-build / older / mismatch, with reasons, the files an update replaces and the user files it keeps; `pair_status` reads `TAUFWPAIR`/`TAUFWNEED` from the ROM and checks the bitstream against `KNOWN_BITSTREAMS`, seeded from the alpha.3/alpha.4 release gate; `post_install_check`: seven checks, worst status wins, `to_text()` for the saved report). Findings: a package cannot reveal its bitstream's `CORE_VERSION`, so pairing is verified only for bitstreams in the table (others read "cannot verify", never a failure); the shipped core declares slot names over 15 characters and works, so that Analogue limit is not enforced. Not done yet: Tauri/CLI wiring, catalog-cache clearing and `._` sweep in the install itself, backup-and-rollback, GitHub check (needs the HTTPS client decision), Refresh library (1d).

**`tau-assets.bin` read-modify-write (2026-10-08, merged to `main`; archive tag `archive/taua-roundtrip`).** Roadmap item 3's first half: saving themes, by install or Export, no longer deletes the card's meter presets (`METR`) or Halcyon user EQ presets (`PRST`). `pack_assets_keeping`/`kept_sections` in `assets.rs`; `appearance_export` gained an optional `keep_from` (the opened file); a newer container version is refused; the 8-section and 64 KiB limits are enforced. 185 Rust tests with serde, strict clippy, fmt and svelte-check clean. Built from a Tau Alpha session at the owner's request (Tau Alpha review `RELEASE_SYSTEM_REVIEW_2026-10-08.md` H1); merged fast-forward on 2026-10-08 after review (one fix: the required-slot check keeps the old `Cores/<id>/` fallback).

**Release manifests and the new card layout (2026-10-08, merged to `main`; archive tag `archive/release-compat`).** Built from a Tau Alpha session at the owner's request (Tau Alpha review `RELEASE_SYSTEM_REVIEW_2026-10-08.md`), engine only, no UI wiring yet. **`tau_core::compat`:**
- `parse_compat` reads `tau-compat.json` schemas 1 and 2. It refuses any other schema (new error code 54, `InvalidReleaseManifest`) and ignores unknown keys.
- `identify_installed` names the installed release by hashing its owned files. It removes the guesswork behind `SameDateDifferentBuild` once releases carry the file.
- `persist_changed_since` implements the union rule over skipped releases from `persist_registry`.
- `check_card` follows the same rules as Tau's reference `tau_compat.py check-card`.
- `compare_tags` gives SemVer precedence (`dev < preview < rc < release`).

**Paths for Tau's layout change (H4).** `tau.rom`, `tau-cold.bin` and `tau-loading.bin` move to `Assets/<platform>/<core>/` with core-specific data slots. Omega accepts both places:
- `update.rs`: the build identity, and the required-slot check, which now honours parameter bit 1;
- `diagnostics.rs`: the file list.

**Tests:** 7 new; 191 Rust tests with serde, strict clippy and fmt clean. **Cross-implementation check:** a real Tau dev-package manifest parsed and checked clean in both implementations, and both reported the same single error after a one-byte ROM change (`TAU_COMPAT_CASE=<dir>` runs it).

**Gate:** H4 is on Tau's `release-system` branch, not on Tau `main` (D-015) and not yet confirmed on a Pocket. Merging this is safe either way (old layout still read), but the Tau layout itself waits for the card probe.

**Manifest wiring (2026-10-08).** `update::assess_update_with`, `assess_with`, `pair_status_with`, `post_install_check_with` take release manifests (`compat::CompatDoc`); the old functions are the same with none. A manifest names the installed and packaged builds by release tag (tags order two same-day builds exactly), supplies the bitstream `CORE_VERSION` (outranks `KNOWN_BITSTREAMS`, and vouches for a ROM without a marker), lists the persisted ids an update changes (`UpdateReport.persist_changed`), and a schema-2 manifest adds a `release layout` item (`compat::check_card`) to the post-install check. Tested with schema-2 manifests built from the real zips' own hashes; Tau's own manifest is not on Tau main yet. Still open: fetching `tau-compat.json` in the GitHub check (`ureq`), reading a dev package's manifest beside a local zip, UI wiring.

**GitHub update check (2026-10-08, roadmap 1b).** Owner decisions: the check runs automatically at start (after a one-time notice, with an off switch in Settings), the update is never automatic; the compatibility table comes from the release (`tau-compat.json`). `tau_core::release_check` is the pure logic (real fixture `testdata/github/releases.json`); `src-tauri/src/updates.rs` does the fetching with `ureq` (+15 crates, +2 MB, see `docs/DEPENDENCIES.md`); `UpdateBanner.svelte` shows the notice and the alert. Verified live against the real repository: release list read, zip downloaded, hash checked against `SHA256SUMS.txt`, zip inspected (`cargo test -- --ignored live_check` in `src-tauri`). Findings: the real releases carry two zips per core (`alfatreze.TAU_0.6.0-alpha.3_2026-10-04.zip` and the plain `alfatreze.TAU_0.6.0_2026-10-04.zip`) but `SHA256SUMS.txt` lists only the plain ones, so only listed zips are offered; no release has a `tau-compat.json` yet, so installed builds are identified by date until one does. Not run in the app UI (browser suite needs Playwright), svelte-check clean.

**Install plan (2026-10-08, roadmap 1a/1c, plan stage only, nothing executes).** `tau_core::install_plan::plan(zip, card, manifests, allow_downgrade)` returns one reviewable `InstallPlan` with a confirmation `id`: the update verdict and pairing result, the file plan, **what to back up first** (installed files that would be overwritten, manifest-obsolete files, the five catalog caches), what to remove (obsolete files, those caches, `._` stubs beside files the install writes), the user files kept, superseded numbered test cores (offered, never auto-removed), free space on the card, `nothing_to_do`, a `refused` reason (pair the Pocket would black-screen on, mismatching core, downgrade not chosen, card too full) and `cautions` (downgrade, same-day builds, pairing not checkable). Finding: `package::plan_install`'s `id` covers the zip and destination but **not the card's current contents**, so `still_current` compares the per-file states instead. Next, with approval at each card write: the executor (backup outside the card, verified, replace, remove, clear caches, sweep, post-install check, journal, rollback from the backup), tested on scratch folders first, then the owner's `CARDWRITE` card.

**Install executor (2026-10-08, roadmap 1a/1c; scratch folders only, no real card written).** `tau_core::install_exec::execute(zip, card, plan, confirmation, backup_root, manifests)`: checks the token, refusal, a backup outside the card and plan freshness; copies everything it will overwrite or remove to `<backup_root>/<plan id>/files/` and **reads each back and hash-checks it**; writes `install-journal.json` before the first card write; writes the package files; removes obsolete files, the five catalog caches and `._` stubs; runs the post-install check per core (`report.ok()`); **any failure after the backup rolls back by itself**. `rollback(card, backup_dir)` restores from the journal alone (re-verifies each backup hash first, refuses another card's backup or a damaged one, removes files and folders the install created, safe to run twice). New error code E55 `InstallRefused`. Tauri commands `plan_core_update`, `execute_core_update`, `rollback_core_update` (card write lock held; backups under the Settings backup folder's `installs/`, else the app data dir) are wired but have no UI and pass no manifests yet. Tests (9) cover update, rollback to byte-identical (except swept `._` junk), first install rolled back to an untouched card, a mid-way failure rolling itself back, every pre-write guard, a repeated plan, a damaged backup, same-build no-op, wrong-card journal. Still owed: a real-card run on `CARDWRITE` (needs the owner's approval), UI for plan review, manifests passed from the GitHub check, a note that a `.part`/power-loss mid-run leaves the journal in state `started` (rollback works from it).\n\n**Plan-review UI (2026-10-08).** `ui/src/lib/UpdatePlanView.svelte`, embedded in the Packages page under the inspected package: *Review update* shows the verdict per core with reasons and the pairing result, a downgrade checkbox (re-plans), refusals and cautions, the safety net in plain words (what is backed up and where, caches cleared, stubs removed, obsolete files, files kept, persisted settings that may reset, superseded test builds left alone, space), the per-file list, then *Confirm and install*; the result shows the post-install checks and an *Undo this update* with its own confirmation. The old plain-file plan stays, relabelled. Checked in a real browser against `dev-mock.ts` (mocks added): review, install, report and undo all render and work; svelte-check clean. Not exercised against the real backend from the UI, and the browser suite has no test for it yet. Install still passes no manifests.\n\n**Manifests passed into plan and install (2026-10-08).** `release_check::{manifest_matching_zip, sibling_manifest, save_cached, load_cached, manifests_for_install}`: a plan now knows (a) every `tau-compat.json` the GitHub check or a download has seen (kept in the app cache, `manifests/`, so planning works offline) and (b) a dev package's own `tau-compat.json` beside the zip, **used only if one of its packages is exactly that zip by SHA-256** (another zip's manifest never vouches for this one; the sibling wins over a cached manifest for the same release). `plan_core_update` and `execute_core_update` build the list the same way, so the confirmation token matches; a download also writes the manifest beside the zips. Effects: release tags in the verdict, manifest `CORE_VERSION` for pairing, obsolete files in the backup/removal, persisted-id changes, and the `release layout` item in the post-install check. 224 tests, clippy clean; not exercised with a real Tau manifest (none published on Tau main yet).\n\n**First real-card install run (2026-10-08, `CARDWRITE`, spare card, owner-approved step by step).** Plan: read-only, card proven byte-identical. Install of the real `alfatreze.TAU_0.6.0_2026-10-07.zip`: 15 files written and checked byte for byte, the 5 catalog caches backed up (outside the card, hash-verified) then cleared, post-install check passed except the expected "no library yet"; `alfatreze.CARDWRITE02` and `Test Album` untouched. **Three real bugs found only on the real card (macOS/fskit creates a `._` companion for every file and folder it writes) and fixed:** (1) the executor swept only stubs that existed at plan time, so the install's own writes left 19 (15 reported by the check): it now sweeps companions of everything it wrote, after writing; (2) rollback removed the 15 files but left their folders and companions: the journal now records `created_dirs`, rollback removes the companions, then only the folders the install made (an older journal falls back to the folders above created files); (3) rollback's *restore* writes created 5 new companions in `System/`: a companion that was not there before a restore is now removed after it. Rollback on the card: 5 files restored, 15 removed, folders and `._` for them gone; the 5 `System/._*` from bug 3 were still on the card when it ran (deleted with the owner's OK; the card then matched the before-snapshot on every file hash). **Re-run with the fixed code (same day, owner-approved): install swept all 19 companions (the check's `stray files` item passed), rollback restored 5 / removed 15 and the card then matched the before-snapshot on every file hash, `._` files included; journal state `rolled_back`. Not tested: booting the Pocket from the installed core, and an update (older to newer) on a real card.** Artefacts: `../tau-omega-install-run/` (card copy before, `before.sha256`, the backup and journal). Gated test: `install_exec::tests::real_card_install_run` (modes plan/install/rollback, env vars in its doc comment).\n\n**Refresh library (2026-10-08, roadmap 1d; scratch folders and a mocked browser only, no real card write).** `tau_core::refresh`: `index_state` (cheap health: present, valid, rooted at this core, listed files missing), `plan_refresh`, `execute_refresh`, `rollback_refresh`. The plan lists every file the library would skip or change, each with a plain reason: non-ASCII names (renamed to the ASCII form, folders before the files inside them), name collisions after folding (case-insensitive, as exFAT; left alone and kept out of the library), paths over 200 bytes with the core's prefix (kept out), formats the Pocket cannot play (.m4a, .wav, ...), unreadable tags and ID3v2.2 (listed by file name), capacity. Playlists (`.m3u`) that point at renamed files, absolute or relative, are rewritten to follow. Execution: token and backup-outside-card guards, plan freshness, backup of the old index and every playlist it rewrites (hash-checked, journal), renames, playlists, `._` sweep, rebuild with the excluded files filtered out, verify against the files on the card, **any failure rolls back by itself**; `rollback_refresh` undoes a run from the backup alone. A folder with no playable music never replaces a working library. New error code E56 `RefreshRefused`. Tauri commands `library_health`, `plan_library_refresh`, `execute_library_refresh`, `rollback_library_refresh`; UI `RefreshLibrary.svelte` in the core detail panel (health badge plus *Refresh library…* with findings list, safety text, confirm, report and undo), checked in a browser against mocks. 11 engine tests. **Not covered: a file's sample rate/bit depth (the engine does not read it), so a file the Pocket refuses for that reason is still indexed.** **Real-card run on `CARDWRITE` (owner-approved; a throwaway `Assets/refreshtest/common` with accented, colliding and unplayable names, two real MP3s from Test Album, a playlist; removed afterwards, card byte-identical to the original snapshot): plan read-only; refresh renamed 2 folders, rewrote the playlist, rebuilt a 4-track library rooted at the core, verified; rollback restored names, playlist and absent index byte for byte. Three real findings fixed: (1) macOS stores `é` decomposed on exFAT (`e` + U+0301): handled by the renames, and a playlist spelled in the composed form is matched through the plain-letter form; (2) rollback swept every `._` file, including ones that were there before: it now removes only the companions its own restores and renames create; (3) a folder carrying extended attributes shows a `._` file that cannot be deleted, so stubs no longer count against `nothing_to_do`.**\n\n**Spotlight marker for Pocket cards (2026-10-08, owner decision: whole card, ask once, then a setting).** `tau_core::marker` (`find_card_root`, `ensure`, `remove`, `is_present`): an empty `.metadata_never_index` at the card root (a Pocket card = a folder with both `Assets` and `Cores`; nothing is ever written to a plain folder; `remove` only deletes an empty file of that exact name). Setting `card_marker` in the prefs (`ask` default, `on`, `off`). Host: every card-write command now goes through `begin_card_write(app, path)` (takes the write lock and, when the setting is `on`, ensures the marker first, best effort) instead of `card_write_guard()`; commands `card_marker_status`, `set_card_marker` (saves the answer and, for `on`, adds the marker to the open card now), `remove_card_marker`. UI: `CardMarkerPrompt.svelte` asks once when a Pocket card is open and the setting is `ask` (plain words, what it is and that it can be turned off in Settings); Settings has *Keep Spotlight off Pocket cards* with Turn on/off and *Remove from this card*; *Reset notices* asks again. **Layout bug found and fixed while building it:** the root `main` is a two-column grid, so an element inserted before the pages (the update banner, which would have shown on first launch) pushed the page into the wrong cell; pages and the two bars now sit in one `.content` column. Not applied to `CARDWRITE` yet (nothing on the card was changed for this); the stuck Trash item on that card is still open.\n\n**Tau Alpha's new release system, evaluated (2026-10-08).** It is on Tau Alpha `main` now (`release-system` merged, `dc9d21d`). Omega checked against packages built by Tau's own tools for all five channel cores: the manifest, install, check, migration from the old layout and Tau's own `check-card` all agree, and the earlier gated tests now run and pass. **Seven findings were reproduced, three unsafe, none fixed yet; see `docs/RELEASE_SYSTEM_IMPACT_2026-10-08.md` and ROADMAP 1e.** Gated tests: `crates/tau-core/tests/new_layout.rs`.\n\n**How to run things.** `cargo test --workspace --features tau-core/serde`; `cargo clippy --workspace -- -D warnings`; `cargo fmt --all -- --check`; `cd ui && npm run check`; test build: `tools/dev-build.sh` (next number automatic).
Browser suite: needs Playwright and a Chromium: `npm i -g playwright` (or any install), `cd ui && npx vite --port 5199 --strictPort &`, then `CHROMIUM_PATH=<headless chromium> URL=http://localhost:5199 NODE_PATH=$(npm root -g) node scripts/workbench-test.cjs`
(expect 174 checks; the install the last session used lived in a temporary folder and is gone). Real-card tests are `#[ignore]`d and gated by environment variables, read-only unless stated: `TAU_REAL_CARD=/Volumes/Pock cargo test -p tau-core real_card -- --ignored --nocapture`
(plan/diagnostics read-only), `TAU_REAL_WRITE_MEDIA=... TAU_REAL_WRITE_BACKUP=...` (theme install write), `TAU_REAL_SYNC_MEDIA/LIB/BACKUP` (add-and-remove sync). **Never write to a card without the owner's approval; use `tau_dev_67` or a throwaway core, backups go outside the card.**

**Traps.** `cp -a`/Finder leave `._` stubs on exFAT (package installs do not sweep them yet: roadmap 1a); a package carries no alpha number (`core.json` is `0.6.0` for every alpha): compare by `date_release` and file hashes; `tau-assets.bin` is replaced whole on save (drops `METR`/`PRST`: roadmap 3);
Omega's QR reader misses grid reports (roadmap 2); `ci.yml`'s browser-suite step has never been seen to run on GitHub; the card may carry a second volume (`CARDWRITE`): not ours.


**Updated 2026-10-02: two parallel sessions were integrated — read "Library workbench, and the integration of two parallel sessions" first.** Sections dated before that describe the earlier session's work and may name files (`CardsView`, `SyncView`, `connection_kind`) that the integration did not carry over; each such section carries an integration note.

Updated 2026-09-26 (core removal, the full TAUD1 QR decoder, real hardware write validation,
screenshot discovery, a UX/UI review with two real bug fixes and a screenshot gallery, fixes for
`cargo tauri dev` and a missing event capability found running the real app for the first time,
known/mounted-card auto-open, a Cards-screen redesign — player-core cards, a platform-category
signal, "Set as player", a detail side panel, and a help panel replacing the old read-only text —
a sidebar active-card/-core switcher, real per-core icon.bin decoding, `TIM1` cover-image
decode/encode, cover-sidecar writing wired into Sync, a lazy cover preview in the Sync plan review,
playlist path pickers, extracting the last three inline pages, a Meters UI-structure scaffold against
a synthetic schema, and real USB connection detection (Pocket vs. plain USB storage) driving a
connection-aware card icon, added in sequence). All implementation work is contained in `Tau Omega/`.

## Read these first

1. This file — state, known issues, what to do next.
2. `DECISIONS.md` — D-001..D-013, including the integration target, the licence boundary, and the
   release artifact versioning/layout rule.
3. `PORTABILITY_AUDIT.md` — every P0/P1/P2 item, all done as of 2026-09-22.
4. `FIRMWARE_SYNC.md` — what we assume about tau-alpha, last verified 2026-09-26 against its working
   tree (post-B-294; no new tagged release since v0.4.0).
5. `LIBRARY_WORKBENCH_PLAN.md` (with `LIBRARY_UX_REVIEW.md` and `usability/SYNTHESIS.md`) — the Library
   workbench, the main screen of the app.

This folder is a Git repository, pushed to **github.com/alfatreze/Tau-Omega** (public), branch
`main`, with branch protection (PRs required, admin can bypass) and a GitHub Actions CI workflow
(`cargo fmt`/`clippy`/`test` — default and `serde`-feature builds — across macOS/Windows/Linux, plus
`npm run check`). **Standing instruction (session, 2026-09-23): push plain commits straight to
`main` going forward, no PRs, no waiting on CI** — that superseded the PR workflow CI was originally
set up for. Tagged releases: `v0.1.0`, `v0.2.0`, `v0.3.0`. Current version across
`Cargo.toml`/`src-tauri/Cargo.toml`/`src-tauri/tauri.conf.json`/`ui/package.json` is `0.3.0`. The
firmware project is the sibling `../tau-alpha`, which is read-only from here (D-010).

Release artifacts live under `releases/v{version}/` (`DECISIONS.md` D-013) — show a directory
preview and get approval before committing a new one.

## Current deliverable

**v0.3.0** (tagged, committed): `releases/v0.3.0/` — a macOS aarch64 `.app`, zipped
(`Tau Omega_0.3.0_aarch64.app.zip`), `SHA256SUMS.txt`, `RELEASE_NOTES.md`. No `.dmg` this release —
the bundler's `bundle_dmg.sh` hit a local Finder/AppleScript automation permission error on this
machine (macOS 26.6.2, "Can't set statusbar visible... (-10006)"), unrelated to the app; unresolved,
not investigated further this session. To rebuild: `cd ui && npm run build`, then from `src-tauri`,
`cargo tauri build --bundles app --config '{"build":{"beforeBuildCommand":""}}'` (the default
`beforeBuildCommand` — `npm run build` — fails because it runs from the repo root, which has no
`package.json`; build the frontend manually first instead). If `cargo build`/`cargo tauri build`
fails referencing a `.../Tau Browser/...` path that no longer exists, that's a stale build-script
cache from the pre-rename repo (`rm -rf src-tauri/target/release/build/tauri-* src-tauri/target/release/build/tau-omega-*`, or the debug-profile equivalent under `target/debug/build/`, then rebuild) —
seen and worked around twice now (clippy, and this release build), never fixed at the root.

## Implemented

### Portable Rust engine

- Byte-conformant Tau index reader, writer, verifier, corruption checks, and golden fixtures.
- Read-only card/core inspection and library capability detection from `data.json`.
- Plan-first sync, verification, destination-index-last publishing, host-side journals, and cover embedding for destination MP3/FLAC copies.
- Core comparison, safe copy, and guarded move with external backup plus second confirmation.
- Persisted-settings reader and history-word decoding foundation.
- Playlist scanning/import rules already used by index building; ordinary relative-path `.m3u` export.
- SHA-256 read-only duplicate grouping.
- Read-only host-side journal reader.

### Desktop UI

- Cards, Sync, Compare Cores, Playlists, Problems, Recent Jobs, and Settings screens.
- Native picker support for staging/media folders, reports, journals, settings files, backup folders, and playlist export paths.
- Playlist scanning, warning display, selected-playlist `.m3u` export.
- Read-only duplicate Problems surface with empty, loading, results, and error states.
- Session job history plus manual host-journal loading.
- Settings display with friendly known Tau labels and decoded library-history words.

### Architecture improvements

- `tau-core::diag` owns persisted-settings parsing; Tauri only adapts it.
- `tau-core::playlist` owns `.m3u` export.
- `tau-core::duplicates` owns duplicate detection.
- Shared UI contracts are in `ui/src/lib/types.ts`.
- Tauri invocation is isolated in `ui/src/lib/backend.ts`.
- Typed feature commands are in `ui/src/lib/tau-api.ts`.
- Settings, Jobs, Playlists, Problems, and Library views are extracted Svelte components.

### Portability boundary (P0-1..P0-3, 2026-09-22 — see `PORTABILITY_AUDIT.md`)

All three P0 items are done, each its own commit:

- **P0-1** (`root_prefix` / index status): `tau_core::root_prefix(&Path)` is the single
  implementation of the `/Assets/<platform>/common/` rule; the CLI's `prefix()` and the Tauri
  adapter's `root_prefix()` are gone, both call the engine now. `Core::index_status:
  IndexStatus` (`NoIndex`/`Ready { tracks }`/`NeedsRepair`) is computed by `inspect_card` itself;
  the Tauri adapter no longer re-derives the media-root path or re-reads/re-parses the index —
  it only maps the enum to a display string.
- **P0-2** (structured warnings/errors): `TauError` is `{ code: ErrorCode, message: String }`.
  `ErrorCode` 11-17 mirror the firmware index loader's own E-codes; 30+ are engine/domain codes
  (`InvalidMediaRoot`, `ConfirmationMismatch`, `SourceChangedSincePlan`, `Cancelled`, ...). Every
  `Vec<String>` warnings field (`Card`, `Scan`, `SyncPlan`, `SyncReport`) is now `Vec<Warning>`
  (`{ code: WarningCode, message: String }`). The CLI's process exit code is the error's numeric
  code (clamped to a byte) for engine failures, `2` for usage mistakes — verified end to end
  against a scratch copy of the real `../tau-alpha/dist` card: a bad destination path exits `30`
  (`InvalidMediaRoot`). Tauri commands return a serialisable `ApiError { code, message }` instead
  of a flattened string; the UI's `errorMessage()` picks `.message` for display.
- **P0-3** (progress/cancellation): `ProgressObserver` (blanket-implemented for
  `FnMut(Progress) -> bool`, no runtime dependency) threads through `scan_dir_with_progress` and
  the whole `plan`/`execute` family; returning `false` cancels with `ErrorCode::Cancelled`,
  checked between units of work. Tauri wires this to a `job_id` + `"tau://progress"` window
  event + a `cancel_job` command; the sync screen shows a live stage/done/total line and a
  Cancel button.

Each commit builds and passes its own tests standalone (verified by reconstructing the three as
separate, individually buildable layers rather than one combined diff): `3046b28` (P0-2),
`4eaa432` (P0-1), `0c7fe6c` (P0-3).

### P1-1 — optional `serde` feature (2026-09-22)

Every public `tau-core` type now derives `Serialize`/`Deserialize` behind a `serde` cargo feature,
off by default (verified: the default `cargo build -p tau-core` does not compile `serde` at all).
`ErrorCode` keeps a hand-written impl so it stays the plain `u16` wire shape every boundary already
used (not the derive's PascalCase default); the fieldless enums (`WarningCode`, `CopyState`,
`DifferenceState`, `IndexStatus`, `Stage`) use `#[serde(rename_all = "snake_case")]` to match the
hand-written wire strings. Checked by `crates/tau-core/tests/serde_feature.rs` (compiled only with
the feature) and by `docs/DEPENDENCIES.md`.

`src-tauri` now enables the feature and its DTO layer shrank from 13 structs to 7: `ApiError`,
`WarningView`, `SettingView` and `DifferenceView` are gone — commands return `TauError`, `Warning`,
`PersistedSetting` and `MediaComparison`/`MediaDifference` (via `#[serde(flatten)]`) directly.
`CoreView`, `SyncPlanView`, `PlaylistView`, `MediaScanView`, `LibrarySummaryView`, `ComparisonView`
and `DuplicateView` stay: each does presentation (an English status sentence) or aggregation
(counts not stored on the engine type), not routing around a missing `Serialize` impl. The UI's
wire-visible shapes are unchanged except `execute_sync`/`execute_core_copy`/`execute_core_move`,
which now return the engine's own `SyncReport` (a superset of the old result view — `plan_id`,
`deleted` and `index_sha256` are new, additive fields); `ui/src/lib/types.ts` gained a `SyncReport`
type to match.

### P1-2 — no panics on caller input (2026-09-22)

`build_index`'s `entries[i].tags["_tno"].parse::<u16>().unwrap()` turned out to already be safe in
practice (`build_index` sets `_tno`/`_title` on every entry itself, just before reading them back),
but the indexing style was one refactor away from a real panic, so it's now `tno_of`/`title_of`
helpers that fall back to a safe default (`0`/`"Track"`) rather than index-and-unwrap — safe by
construction, not by an invariant that could quietly break. A second, genuinely live panic was
found in the same pass: `sync::plan`'s public `sources: &[PathBuf]` reached a bare
`.file_name().unwrap()` for a source path with no derivable file name (`/`, `.`, a bare drive
letter) in two places; both now go through a `required_file_name` helper returning
`ErrorCode::InvalidPathReference`. New tests:
`build_index_does_not_panic_on_a_hand_built_entry_with_no_tags` (`tests/conformance.rs`) and
`required_file_name_does_not_panic_on_a_nameless_path` (`sync.rs`). All byte-conformance tests
still pass unchanged — this was a pure defensive refactor with no behaviour change on valid input.

### P1-3 — collapsed telescoping constructors (2026-09-22)

`plan` -> `plan_with_options` -> `plan_with_features` -> `plan_with_layout` (four deep) is now one
public `plan(sources, common, root_prefix, options: PlanOptions, progress)`, where `PlanOptions {
mirror, embed_covers }` derives `Default`. `plan_with_options` and `plan_with_features` are gone.
`plan_core_copy` stays separate (a distinct whole-library-copy operation, not "plan with more
options") and now forwards `PlanOptions::default()` into the same private impl. Every call site
(tau-cli, the Tauri adapter, this crate's own tests) was updated to match; verified end to end
against a scratch copy of the real `../tau-alpha/dist` card that plain and `--mirror` plans still
produce distinct tokens as before.

### P2 — plan token and a parser fuzz target (2026-09-22)

**P2-1:** the plan id was a SHA-256 truncated to 32 bits, formatted `T2-xxxxxxxx` (thin for a token
that may be persisted or handed across a process boundary, and the prefix leaked an internal
roadmap phase label). It's now the full 64-character SHA-256 hex digest, unprefixed. Confirmation
everywhere is a plain string comparison, so nothing else needed to change. New test:
`plan_id_is_a_full_sha256_hex_digest_with_no_phase_prefix`.

**P2-2:** re-derived every offset `walk`/`string_at`/`track_path` use and confirmed each is
bounds-checked by `parse()`'s own section-table validation before use — but that needed proof, not
just re-reading the code. New `crates/tau-core/tests/fuzz_lite.rs`: a dependency-free, deterministic
test that corrupts real fixtures' section offsets/lengths, root string offset and record counts to
boundary-heavy values, **recomputes both CRCs** so the mutation reaches the offset-driven logic
instead of failing at the CRC gate (the audit's exact gap: "a crafted-but-CRC-valid file driving
offsets is not covered"), and asserts no panic. Runs in ordinary `cargo test`; found none across
9,000 trials. Also added a standalone `cargo-fuzz` scaffold under `fuzz/` (its own `[workspace]`,
zero effect on the main build) for real coverage-guided fuzzing — not run in this session (no
`cargo-fuzz`/nightly toolchain available here); see `docs/DEPENDENCIES.md`.

## Validation

- `cargo test` (workspace): 75 `tau-core` unit tests passing as of 2026-09-26 (grown from 20 across
  this project's features — Library/Problems/Job-history/Playlist/Storage/Backup/Package/diag/
  Remove/taud/screenshots/image/sync-art-sidecar — each with its own tests against real or synthetic
  fixtures), plus 6 index conformance, 4 card
  inspection, 1 fuzz-lite, 2 testkit; +6 more in the feature-gated `serde_feature.rs` (only compiled
  with `--features tau-core/serde`). Re-run `cargo test --workspace` for the current exact count
  rather than trusting this number as it ages.
- `npm run check`: zero Svelte errors on the last validation.
- `cargo clippy --all-targets`: clean apart from seven pre-existing `clone`-on-slice warnings in
  `sync.rs` test code (one more than after P0-3, added by the new plan-id test following the same
  pre-existing idiom) and one `#[allow(clippy::too_many_arguments)]` on
  `journal::execute_core_move_to_journal`, explained in a doc comment (mirrors
  `sync::execute_core_move`'s own pre-existing parameter count).
- `cargo-tauri build`: builds clean with `tau-core`'s `serde` feature enabled (`src-tauri/Cargo.toml`).
- `cargo metadata` from the repo root still lists only `tau-core`/`tau-cli`/`tau-testkit` —
  `fuzz/`'s own `[workspace]` keeps it fully isolated from the main build.

## Known issues and incomplete wiring

- **Open, 2026-09-29 (cross-project, from Tau-Alpha):** Tau Omega running (even just open, not
  actively syncing) appears to hold the Pocket's mounted SD card in a way that blocks other
  processes from touching it — observed directly in the sibling Tau-Alpha session: `ls /Volumes/`
  (and other basic filesystem calls) failed there with no card listed while Tau Omega was open, and
  the mount appeared immediately once the owner closed Tau Omega. Not yet root-caused on this side —
  candidates worth checking: a held file handle from a background watcher/poll (e.g. a
  `fs::read_dir`/tokio task left scanning the card path), a Tauri asset-protocol scope keeping the
  volume referenced, or a lock file Tau Omega writes and never releases while the window is open. A
  fix should let the OS unmount/eject the card cleanly whenever Tau Omega has no operation actually
  in flight against it, not just when the app is fully quit. Needs someone to reproduce with Tau
  Omega open + idle, then narrow with `lsof`/Activity Monitor's "Open Files" against the mounted
  volume path before touching any code.
- **Fixed 2026-09-26:** playlist export now has a native save-dialog picker (filtered to `.m3u`); the
  rename/create/import destination fields gained a `<datalist>` of the media root's own already-known
  `.m3u` filenames (from the existing scan result, no new backend command) so an existing file can be
  picked instead of retyped, while free typing for a new name still works. See "Playlist path pickers
  and page extraction" below.
- **Fixed 2026-09-26:** Cards, Sync and Compare Cores are now extracted components (`CardsView.svelte`,
  `SyncView.svelte`, `CompareView.svelte`), matching the `BackupView`/`PackageView`/etc. pattern —
  `App.svelte`'s own template shrank from ~110 to ~25 lines across these three pages. See "Playlist
  path pickers and page extraction" below. *Integration note 2026-10-02: this extraction was not
  carried onto the Library workbench base; Cards and Compare are inline in `App.svelte` there and the
  Sync page no longer exists.*
- **Fixed 2026-09-22 (P0-1/P0-2/P0-3/P1-1/P1-2/P1-3/P2):** every item in `PORTABILITY_AUDIT.md` is
  now done — the three P0 boundary defects (duplicated root-prefix/index-status logic,
  English-only warnings and errors, no progress/cancellation), P1-1 (optional `serde` feature; DTO
  layer shrank from 13 to 7 structs), P1-2 (no panics on caller input), P1-3 (collapsed
  `plan_with_*` into one `plan(..., PlanOptions, ...)`), and P2 (full-width unprefixed plan token;
  a fuzz-lite regression test plus a `cargo-fuzz` scaffold for the index parser). See "Portability
  boundary", "P1-1", "P1-2", "P1-3" and "P2" above.
- **Fixed 2026-09-22:** library capability detection never matched a real card (it read `data.json`'s
  `data` key as an array; the real APF layout is `data.data_slots`), so every shipped Tau core showed
  as "legacy". The fixture had invented the shape, and nothing tested `inspect_card`. See
  `FIRMWARE_SYNC.md`. Two firmware-side questions remain open there: the art file's data slot is
  double-booked with the Phase G cold image, and its pixel format is unconfirmed — both due before
  thumbnails can be built.
- **Fixed 2026-09-23:** the Library screen is now user-accessible end to end — nav button, native
  folder picker, `scan_library` (renamed from `summarize_library`) returning real `TrackRow`s
  (title/artist/album from tags, filename fallback, duration, format), progress/cancel during the
  scan, a search box plus MP3/FLAC filter, and a hand-rolled virtualised track table (fixed row
  height, overscan window, `translateY`) verified against 12,000 synthetic rows in a real browser
  session. Incidental find while verifying it: a pre-existing Svelte CSS-scoping bug meant
  `App.svelte`'s shared rules (`.jobs-panel`, `.picker`, `.picker-row`, `.settings-card`,
  `.settings-values`, `.comparison-counts`) never applied to *any* child-component overlay screen
  (Jobs/Playlists/Problems/Settings, not just Library) — a component's `<style>` block only scopes
  to its own template. Fixed by moving those rules into the already-global `ui/src/styles.css`.
- **Fixed 2026-09-23:** Problems now covers five categories, not just duplicates — new
  `tau_core::problems::find_problems` (replacing the old bare `find_duplicates` command, renamed
  `find_problems`) also flags missing title/artist tags, ID3v2.2 tags (the cover embedder only
  handles v2.3/v2.4), path issues (non-ASCII names that would be renamed on sync, paths over the
  firmware's 200-character limit, and names that collide once folded to on-card ASCII — reusing
  `ascii_name`), and folders with neither a folder-level cover file nor any embedded APIC/PICTURE
  art (new `cover::has_embedded_cover`, read-only). `ProblemsView.svelte` groups results by category
  with counts; verified in a browser against synthetic data covering all five kinds. FAT32-specific
  checks are not covered — nothing in this engine writes to a card yet, so there is no FAT32 path to
  validate against.
- **Fixed 2026-09-23:** Job history now persists across restarts through a configured reports
  directory instead of one-file-at-a-time manual loading. `journal::execute_to_journal` and
  `execute_core_move_to_journal` now record a `kind` (`sync`/`mirror`/`core_copy`/`core_move`) in
  every journal, and new `journal::list_journals` lists every journal in a directory, newest first,
  skipping anything unreadable rather than failing the whole listing. The Tauri adapter persists the
  user's chosen directory as one small file in this app's own config directory (`get_reports_dir`/
  `set_reports_dir`, via `tauri::Manager::path().app_config_dir()`) and adds `list_journals`. In
  `App.svelte`, once a reports directory is set, `runSync`/`runCoreCopy`/`runCoreMove` write their
  journal there automatically (a generated `{dir}/{timestamp}-{kind}.json` path) instead of the
  manual manifest field, and the Jobs page auto-lists history from it with a "Details" button per
  entry opening the full journal JSON — replacing the old one-line summary. The manual single-file
  loader stays, for a journal outside the configured directory. Verified against synthetic journal
  data in a browser (list, kind labels, state, and the detail panel).
- **Fixed 2026-09-23:** Playlists now support create, rename, reorder, and import, not just read and
  export. New `tau_core::playlist::{PlaylistPlan, plan_write, plan_rename, plan_import, execute}`
  follow the same plan -> review -> confirm -> execute shape as `sync::plan`/`sync::execute`: a
  content-hash `id` gates `execute`, so a stale confirmation refuses. `plan_write` handles both
  create and reorder (writing an ordered track list to a file); `plan_rename` moves the `.m3u` file
  while normalising any bare (folder-relative) lines to root-rooted form first, so the playlist keeps
  resolving correctly from its new location; `plan_import` matches each line of an external `.m3u`
  against the media root's tracks (first by root-relative path, then by unique bare filename),
  listing anything unmatched in `PlaylistPlan::dropped` rather than silently keeping or dropping it
  unreported. `Playlist` gained a `file` field (which `.m3u` it was read from) so a front-end can
  target these without re-deriving the scan's own naming/folder-collapsing rules. New Tauri commands
  `plan_playlist_write`/`execute_playlist_write` (create+reorder), `plan_playlist_rename`/
  `execute_playlist_rename`, `plan_playlist_import`/`execute_playlist_import`; `scan_media`'s
  `MediaScanView` now resolves each playlist's tracks to relative-path strings (`PlaylistDetailView`)
  instead of a bare count, since the Playlists page needs them to reorder in place. `PlaylistsView.svelte`
  gained reorder (up/down per track), rename, create (paste-in track paths), and import (with a
  dropped-lines list) sections, each with its own plan/review/confirm flow. 7 new engine tests;
  verified end to end in a browser against synthetic scan/plan data (reorder swap+save, import with
  2 matched/2 dropped lines).
- **Fixed 2026-09-23:** Storage planning and a generic backup dry-run, both read-only (per
  `IMPLEMENTATION_PLAN.md`'s phase-2 "safe dry-run now; validation later" — an execute path for
  backup is deliberately not built; that's real-card-write territory, item 7). New
  `tau_core::storage::{VolumeSpace, CapacityCheck, check_capacity}` reports free/total space on a
  path's volume (walking up to the nearest existing ancestor for a destination that doesn't exist
  yet) and whether a plan's `bytes_to_write` fits after a 16 MiB safety margin. This needed the
  `fs4` crate (owner decision, since std has no cross-platform statvfs equivalent and this crate's
  audited "no `process::Command`" property rules out shelling out to `df`) — a real jump from
  `tau-core`'s usual 3 dependencies to 4 direct (+7 transitive via `rustix`/`windows-sys`), scoped
  to `--no-default-features --features sync` and written up in `DEPENDENCIES.md`. New
  `tau_core::backup::{BackupItem, BackupPlan, plan}`: unlike `compare::media_roots`, `source`/
  `destination` are not required to be `Assets/<platform>/common` media roots (a backup target is
  commonly just a folder on an external drive), and a destination that doesn't exist yet is treated
  as "nothing to compare against" rather than an error; reuses `compare::files_by_relative_path`
  (now `pub(crate)`) rather than re-implementing the walk-and-hash logic. New Tauri commands
  `check_storage_capacity`, `plan_backup`. New "Backup" nav page (`BackupView.svelte`): plan a
  folder-to-folder backup, see new/updated/unchanged/destination-only counts, bytes to write, the
  capacity check, and the full item list — framed explicitly as preview-only. The existing Sync and
  Compare-cores plan reviews also gained an inline capacity-check line (fits/doesn't fit + free
  space) next to their existing plan summaries. 7 new engine tests; verified in a browser against
  synthetic data (a plan that doesn't fit on Backup, one that fits on Sync).
- **Fixed 2026-09-23:** `read_persisted_settings` never actually read a real card. It looked for
  `variables` at the JSON root, but the real APF layout nests it under `interact_persist`
  (`{"interact_persist": {"magic": "...", "variables": [...]}}`) — found only because real
  hardware-captured `interact_persist.json` files were copied in as fixtures instead of trusting the
  existing hand-written one, the same class of bug `slots_have_library` had (`FIRMWARE_SYNC.md`'s own
  closing lesson, now proven twice). The Settings screen has silently shown nothing from a real card
  since it was written. Fixed by checking `/interact_persist/variables` first, falling back to a bare
  top-level `variables` for older hand-written fixtures/tools. Also added
  `tau_core::diag::{decode_check_summary, read_check_summary}` (see "Deferred" below) and wired a
  "Diagnostic Check summary" card into `SettingsView.svelte`, shown only when persist ids 20-23
  actually decode as one. Verified against the real fixtures in the browser.
- **Fixed 2026-09-23:** core package install/update against a real release zip. New
  `tau_core::package::{PackageManifest, PackagePlan, PackageReport, inspect, plan_install,
  execute_install}`, the same plan -> review -> confirm -> execute shape as `sync`/`playlist`:
  `execute_install` re-hashes every entry against the zip immediately before writing (catches a zip
  that changed on disk since the plan) and reads the written file back to verify it after. Needed the
  `zip` crate (owner decision) — real release zips are deflate-compressed, so structure-only parsing
  wasn't enough; scoped to `deflate-flate2-zlib-rs` only (no `zopfli`, which is compression-only and
  this is read-only), 7 new transitive packages, written up in `DEPENDENCIES.md`. Tested against the
  real `alfatreze.TAU_0.4.0_2026-09-22.zip` copied into `testdata/packages/` (15 real files): first
  install is all-new, a second plan against the now-installed card sees everything unchanged, and
  changing one file on disk makes the next plan correctly call it out as an update and only rewrite
  that one file. New Tauri commands `inspect_package`/`plan_package_install`/`execute_package_install`
  and a new "Packages" nav page (`PackageView.svelte`): choose a zip and a staging-card folder,
  inspect, plan, review the new/updated/unchanged counts and full item list, confirm. Verified in a
  browser against the real manifest shape.
- **Fixed 2026-09-23:** removing an installed core is now implemented. New
  `tau_core::remove::{plan_remove, execute_remove, RemovePlan, RemoveReport}`, the same plan ->
  review -> confirm -> execute shape as `package`/`playlist`: `plan_remove` takes an already-inspected
  `Card` (so it always sees every other installed core) and a core id, always includes `Cores/<id>`
  and that core's own `Assets/<platform>/<id>` subfolder, and only additionally includes the
  platform-wide shared files (`Assets/<platform>/common`, `Platforms/<platform>.json`,
  `Platforms/_images/<platform>.bin`) when no *other* installed core still declares that platform.
  When the whole `Assets/<platform>` folder would end up holding only this core's own subfolder plus
  `common`, the plan removes that one folder instead of leaving an empty directory behind. New
  `plan_remove_core`/`execute_remove_core` Tauri commands (re-inspecting the card each time, matching
  `execute_package_install`'s own re-plan-before-execute pattern) and a "Remove an installed core"
  section on the Packages page: list the card's installed cores, pick one, review exactly which paths
  would be deleted and why (shared or not), confirm. 5 new engine tests against the real
  `alfatreze.TAU_0.4.0_2026-09-22.zip` fixture, including one that installs it twice under two core
  ids sharing `Assets/tau` (the same two-Tau-cores-on-one-card shape tau-alpha's own audit trail
  records on real hardware) to verify the shared files survive removing one of them.
- **Fixed 2026-09-23:** the full TAUD1 QR report is now decoded. New `tau_core::taud` (byte-exact
  port of `tau-alpha/tools/decode_tau_suite.py`'s `parse_record`/`from_text`): `parse_text`/
  `parse_record` decode the `{tag u8, length u8, value}` TLV body (build identity, SDRAM/PSRAM cycle
  histograms, the `CT_AUD` playback window, Decode Profile Sweep entries, and the per-test PASS/FAIL/
  SKIPPED/N/A list with the CT_BLT busy-permille special case) and validate the CRC32 trailer;
  `read_qr_text`/`read_qr_report` decode a screenshot PNG (`png` crate) to greyscale, locate the QR
  grid (`rqrr`, `default-features = false` so it never pulls in a second image crate on top of `png`)
  and parse its text. Added three dependencies (`base64`, `png`, `rqrr`) after measuring the real
  transitive cost (~19 new crates, no C/FFI) in a scratch crate and confirming with the owner via
  `AskUserQuestion`, per `DECISIONS.md`'s `fs4`/`zip` precedent — see `DEPENDENCIES.md`. New
  `read_qr_report` Tauri command (returns `None`, not an error, when an image simply has no QR code)
  and a "Full Check report (QR screenshot)" card on the Settings page: choose a screenshot, decode,
  see every test plus build/SDRAM/PSRAM info — not just the 4-word persisted summary
  `CheckSummary` already showed. 7 new engine tests against the real screenshots in
  `testdata/screenshots/`: a FULL-profile pass (13 tests, all decoded fields cross-checked), a real
  SDRAM-speed FAILURE (verdict, value 506, matching B-060), a USER CHECK short run, a STANDARD run
  with stress tests, and the non-Check now-playing screenshot correctly reported as "no QR found"
  rather than a false decode.
- **Fixed 2026-09-24:** screenshot discovery is now built. New `tau_core::screenshots::{ScreenshotEntry,
  list_screenshots}`: lists every file under a card's `Memories/Screenshots/` (the Pocket's own
  screenshot save location, confirmed by inspecting a real mounted card — `tau-alpha/docs/
  AUDIT_TRAIL.md` B-133), newest first, parsing the Pocket's own `YYYYMMDD_HHMMSS.png` filenames into
  a plain timestamp while still listing anything that doesn't match that shape rather than dropping
  it, and skipping Finder's `._*` junk and non-PNG files. Returns an empty list, not an error, when
  the folder doesn't exist (a normal card that has never taken a screenshot). New `list_screenshots`
  Tauri command and a "Browse screenshots on a card" section on the Settings page, above the existing
  QR-decode card: choose the card root, list its screenshots with timestamp/filename/size, click one
  to decode it directly — no more hunting for a file path by hand. 3 new engine tests, two against the
  real files in `testdata/screenshots/` (newest-first ordering, timestamp parsing, junk-file
  skipping) and one for a file that doesn't match the naming convention.

## Deferred because validation/fixtures are required

- **Done 2026-09-23:** real SD-card write/eject validation — see "Real hardware write validation" above.
- **Done 2026-09-23:** removing an installed core — see "Known issues and incomplete wiring" above.
- **Done 2026-09-23:** the persisted Check-report summary (persist ids 20-23) is decoded —
  `tau_core::diag::{decode_check_summary, read_check_summary}`, a byte-exact port of
  `tau-alpha/tools/decode_tau_suite.py`'s `unpack_words`, tested against three real hardware-captured
  `interact_persist.json` fixtures in `testdata/interact_persist/` (all passed, some failed, and the
  legacy-overload rejection case). See "Known issues and incomplete wiring" below.
- **Done 2026-09-23:** the full TAUD1 QR report is decoded — `tau_core::taud`, see "Known issues and
  incomplete wiring" above.
- **Done 2026-09-24:** screenshot *discovery* — `tau_core::screenshots::list_screenshots`, see "Known
  issues and incomplete wiring" above.
- Real device-specific capability verification.

## Next recommended implementation order

**Boundary work is done — decision D-011.** Every P0/P1/P2 item in `PORTABILITY_AUDIT.md` is now
done (2026-09-22; see "Portability boundary", "P1-1", "P1-2", "P1-3" and "P2" above). `tau-core` is
ready for Pocket Sync to adopt as a crate dependency on the boundary-correctness front; nothing
below is blocked on it. Next:

1. ~~Finish Library navigation, picker, scanned rows, search, filters, and virtualisation.~~ **Done
   2026-09-23** — see "Known issues and incomplete wiring" above.
2. ~~Expand Problems checks from duplicates to format/tag/path/cover issues.~~ **Done 2026-09-23** —
   see "Known issues and incomplete wiring" above.
3. ~~Persist Job history through a configured reports directory and detail view.~~ **Done
   2026-09-23** — see "Known issues and incomplete wiring" above.
4. ~~Add playlist create/rename/reorder/import plan flows.~~ **Done 2026-09-23** — see "Known
   issues and incomplete wiring" above.
5. ~~Add storage planning and backup/package dry-run views.~~ **Storage planning and backup dry-run
   done 2026-09-23** — see "Known issues and incomplete wiring" above. Package dry-run stays out of
   scope until item 6's fixtures arrive (it needs the same zip-reading groundwork as real package
   install, so it isn't worth building twice).
6. ~~Add fixture-based diagnostics, screenshots, logs, and core package workflows when their source
   fixtures are provided.~~ **Done 2026-09-23/24** — see "Known issues and incomplete wiring" above.
   Diagnostics (Check summary and the full TAUD1 QR report), core package install/update, core
   removal, real QR/screenshot fixtures, and screenshot discovery are all in place. Log discovery
   (finding e.g. host-side journals or a firmware log format, if one exists beyond the journal this
   project already writes itself) is not scoped further — nothing has asked for it yet.
7. ~~Validate write operations on a designated test card only after review.~~ **Done 2026-09-23** —
   see "Real hardware write validation" below.

## Real hardware write validation (2026-09-23)

Ran all three write paths against the actual mounted Pocket card (`/Volumes/Pock`, the owner's real
card — every other Analogue core and their real Tau install were present throughout), staged
low-risk to high-risk, each stopped for review before the next:

1. **Sync** (`tau-cli plan`/`sync`): copied 3 real MP3s (from `tau-alpha/work/test-music/`) into a
   brand-new `Assets/tauomegasync/common`. Verified: 3 new/0 unchanged, index built, `tau-cli scan`
   read back 3 tracks.
2. **Package install** (`tau_core::package`): repackaged the real `testdata/packages/
   alfatreze.TAU_0.4.0_2026-09-22.zip` under an entirely separate platform/core namespace
   (`tauomegapkg`/`alfatreze.TAU_OMEGA_PKG` — zero overlap with the real `tau` platform or the
   card's real `alfatreze.TAU`/`TAU_DIAGNOSTIC` cores) via a throwaway scratch binary linking
   `tau-core` directly (no CLI subcommand exists for package/remove yet). `inspect`/`plan_install`
   confirmed all 15 entries `OnlyLeft` before installing; installed; re-`plan_install` showed all 15
   `Identical`.
3. **Core remove** (`tau_core::remove`): removed the just-installed `alfatreze.TAU_OMEGA_PKG`
   (solo-core, non-shared-platform case). Plan correctly listed only the 5 `tauomegapkg`-namespaced
   paths; execute reported 28 files / 2,315,518 bytes removed; verified gone.

**A real, harmless edge case found only by testing on an actual mounted volume:** Finder's
`._*` AppleDouble junk files under `Assets/tauomegapkg/` meant `plan_remove`'s whole-folder-collapse
optimization (removing all of `Assets/<platform>` in one path when it holds only the core's own
folder plus `common`) didn't trigger — the junk files aren't recognized entries, so it correctly fell
back to the two safe per-subfolder deletes instead, leaving those two dotfiles behind rather than
guessing. Not a bug: the fallback is exactly the "only remove what's recognized" safety property
working as designed; cleaned up by hand this time since it was scratch data anyway.

Before and after every stage, the real `alfatreze.TAU`/`alfatreze.TAU_DIAGNOSTIC` core files, the
shared `Assets/tau/common/tau.rom`, and `Platforms/tau.json`/`_images/tau.bin` were SHA-256-verified
unchanged. All scratch namespaces (`tauomegasync`, `tauomegapkg`) were removed after validation and
the card ejected cleanly (`diskutil eject`). See the sibling `tau-alpha` repo's `docs/AUDIT_TRAIL.md`
for the paired log entry.

## UX/UI review (2026-09-24)

Owner asked for a product-design review focused on simple flows, instant feedback, visible
progress, polished UI, and rich content over raw inputs/lists. No installed skill matched "product
design," so this was a direct review — done by actually running the app in a browser (real DOM/
accessibility-tree inspection, not just reading markup), which surfaced two real, verified defects
rather than only opinions:

1. **Every non-Cards/Sync/Compare page kept the Compare page mounted and hidden behind it.**
   `App.svelte`'s router rendered Cards/Sync/(trailing-`{:else}`)Compare inside `<main>`, then
   separately mounted Playlists/Backup/Packages/Problems/Library/Jobs/Settings as
   `position:fixed` overlays *after* `</main>` closed — the `{:else}` fired for every page that
   wasn't Cards/Sync, not just Compare, so Compare's form fields stayed mounted and focusable
   behind whichever page was actually showing. Confirmed via the accessibility tree: two full sets
   of interactive fields present at once.
2. **Content could render past the viewport's right edge on every fixed-overlay page.** Confirmed
   by measuring the DOM directly: Backup's own lede paragraph rendered 182px past a 1024px-wide
   window. The overlay's child `.page` never resolved its `width:100%` against the fixed
   container correctly.

**Fixed:** one exclusive `if`/`else if` chain for all ten page values, all as real children of
`<main>`'s grid content column instead of the overlay hack; `.jobs-panel` (and the "jobs-panel"
class on the six view components that had it) removed; `<aside>` is now `position:sticky` so the
sidebar stays in view as content scrolls, instead of relying on the overlay to cover it. Also fixed
a header-wrapping bug found in the same pass (long lede text pushed a header's button off the right
edge instead of wrapping onto a second line). Verified live: all ten pages now render exactly one
`.page` element each, zero hidden duplicate content, zero horizontal overflow at 1024px width.

**Built:** a real screenshot gallery replacing the plain filename-list-with-a-Decode-button. New
`read_image_data_url` Tauri command (base64-encodes one image file as a `data:` URL — deliberately
not Tauri's asset protocol, which would need broadening filesystem access via a capability/scope
change; see `DEPENDENCIES.md`). The Settings screen's "Screenshots & Check reports" card is now a
master-detail layout: a scrollable row list on the left (unchanged, cheap — no eager thumbnail
loading, since a card can have 100+ screenshots), and a detail panel on the right that shows the
actual selected image alongside its decoded TAUD1 report (or a plain "no QR code in this image"
message) the moment a row is clicked. The two previously separate cards ("Browse screenshots" and
"Full Check report") are now one flow; the manual path-entry field is kept as a collapsed "or
decode a screenshot from elsewhere…" fallback rather than removed. Verified end to end in a browser
against a mocked Tauri backend (`window.__TAURI_INTERNALS__.invoke`) covering the loading, decoded,
and no-QR-found states.

**Not done, deliberately scoped as future work, not started without further direction:** drag-and-drop
onto the Cards screen, a shared toast/progress system wiring the engine's existing `ProgressObserver`
plumbing into visible progress bars everywhere (today only Sync/Library scan use it), cover-art
thumbnails in the core/library lists, and sidebar grouping/icons. See the conversation this session
for the full write-up. ("Recent cards" itself is now done — see below.)

## Running the real app for the first time, and Cards-page fixes (2026-09-24)

Every fix up to this point had only been verified via `npm run dev` in a plain browser (Tauri IPC
mocked or absent). Running the actual `cargo tauri dev` desktop app for the first time surfaced two
more real defects, plus three UX gaps the owner found by using it:

- **`cargo tauri dev` didn't work at all.** `tauri.conf.json`'s `beforeDevCommand`/
  `beforeBuildCommand` ran `npm run dev`/`npm run build` from the repo root, but `package.json` lives
  in `ui/` — every attempt failed with `ENOENT`. Fixed with the object form (`{ "script": ...,
  "cwd": "../ui" }`) both hooks support.
- **The app had no `capabilities/` file at all**, so Tauri v2's default permission set blocked
  `event.listen` the moment the app launched — the `tau://progress` event Sync/Library scan progress
  relies on was silently broken in every real build anyone had made. Added
  `src-tauri/capabilities/default.json` granting `core:event:default` and `dialog:default`. This
  app's own commands (sync/package/remove/taud/screenshots/etc.) need no grant — only Tauri's own
  plugin/core APIs are capability-gated.
- **Choosing a card required a separate "Inspect" click.** Picking a folder now inspects it
  immediately; the manual path field + Inspect button still exist for retyping a path.
- **The core list showed every core on the card**, unfiltered — dozens of unrelated Analogue cores
  (Amiga, NES, GB, …) on a real card, not just Tau ones. Now defaults to Tau cores only (matched by
  id/platform containing "tau"), with a "Show all cores" checkbox for everything else, and an empty
  state explaining why nothing showed.
- **The "View" button on each core did nothing** — no click handler at all. It now jumps to the
  Library screen scoped to that core's actual media root (`Assets/<platform>/common`) and scans it
  immediately.

**Known/mounted-card auto-open**, per the owner's explicit ask ("always open known cards by default
as well as checking cards or mounted analogue pockets on load"): new `get_recent_cards`/
`record_recent_card`/`list_mounted_cards` Tauri commands. Recent cards persist the same way
`reports_dir` already does (one small text file in the app's config directory, most-recent-first,
capped at 8); every successful `inspect_card` call records itself. `list_mounted_cards` checks
`/Volumes/*` (macOS only, matching this app's current bundle target — returns empty on other OSes
rather than guessing at unverified mount conventions) for the same `Cores`+`Assets` shape
`inspect_card` itself checks, done as a cheap directory check rather than a full inspection. On
launch, the app now auto-opens a card without the user doing anything: a currently-mounted Pocket
takes priority over a merely remembered path (since that's almost certainly what the user wants to
see), falling back to the most recent card otherwise. A "Known cards" quick-open row appears on the
Cards page, badged "Mounted"/"Recent", so switching cards is a single click instead of retyping or
re-browsing a path. (This section's own wording and the manual path field it originally described
were superseded the same day — see the redesign below.)

## Cards-screen redesign: player cores, "Set as player", detail panel, help panel (2026-09-24)

Owner feedback after using the redesigned app for real, addressed as one pass:

- **The manual "type a path directly" panel is gone.** It only ever duplicated what the native
  folder picker already does (macOS's own dialog supports typing/pasting a path via Cmd+Shift+G),
  so nothing was actually lost. Replaced with a small "?" help button, fixed to the top-right corner
  across every page, opening a side panel with the same instructions the removed panel's prose gave
  plus a summary of the player-core/plan-review-confirm model below.
- **A real, general signal for "is this a media player core."** New `Core::platform_category`
  (`tau_core`): reads `Platforms/<platform>.json`'s own `platform.category` field (e.g. `"Media
  Players"` — the exact field the real shipped `tau.json` declares), the actual APF metadata for
  this, rather than string-matching "tau" in a core's id. Falls back to the old id/platform
  substring check only when the category is missing entirely (an older or malformed
  `Platforms/*.json`), so a card lacking that file doesn't regress. 2 new tests against the real
  shipped shape and the missing-file case, both through `inspect_card` end to end, not just the
  private helper. `CoreView` now also carries `shortname` (previously read by the engine but dropped
  before reaching the UI) for a core's human name, separate from its dev-prefixed id.
- **Two-tier core display.** Cores whose platform category is "Media Players" (or that the user has
  manually promoted) render as large cards — art placeholder, human name, developer name + a generic
  glyph, track count, a "Library ready"/"Legacy core" chip, and an (i) button opening a detail side
  panel with every field `Core` carries. Clicking the card itself opens that core's library directly.
  Every other core on the card is collapsed behind a "Show N other cores" checkbox, in the existing
  small list format, each row offering **Set as player** — the "even if it's just the media copying"
  exception for a media player Tau Omega hasn't specifically recognised (e.g. a real card's own
  `HarpMudd.Mp3Player`, correctly auto-detected as a player by its platform category in testing,
  demonstrating the mechanism already generalises beyond Tau). New `get_manual_players`/
  `set_manual_player` commands persist the override list the same one-file-in-config-dir way
  recent cards do.
- **A real reactivity bug found and fixed while verifying this live**: `isPlayerCore` originally
  closed over the `manualPlayers` array rather than taking it as a parameter, so Svelte's `$:`
  dependency tracking (which only sees variables referenced directly inside the reactive statement,
  not inside an arbitrary closure) never re-ran `playerCores`/`otherCores` when a manual override
  changed — "Set as player" silently did nothing until an unrelated re-render. Fixed by passing
  `manualPlayers` in explicitly; verified live (via a mocked Tauri backend in a browser) that
  clicking "Set as player" moves a core into the grid immediately, no reload needed.
- **Card-ejection detection**: the manual "Inspect" button is gone from the main flow (auto-inspect
  on choose already covered opening; the header keeps a small, subtle refresh icon next to "Player
  cores on this card" instead of a prominent button). A `window.addEventListener('focus', ...)`
  handler re-checks `list_mounted_cards` whenever the app regains focus — exactly the "possibly only
  a refresh, in case I eject the card" case, since switching back to the app *is* that refresh
  moment — and shows a small inline banner ("This card is no longer connected") with a Reconnect
  action when a currently-open card (one under `/Volumes/`) is no longer in that list. A plain
  staging folder outside `/Volumes/` never triggers this (nothing to "eject").
- **Layout: top-aligned, not centered.** `.page{margin:auto}` centers a grid item both horizontally
  *and* vertically in CSS Grid when the row is taller than its content — auto margins override
  `align-items`, which is why the earlier `align-items:start` fix wasn't enough on its own. Changed
  to `margin:0 auto` (horizontal centering only).
- **The device/card icon is a deliberate placeholder, not the real thing** — no Analogue Pocket icon
  or logo asset was available to embed, and reproducing Analogue's actual trademarked logo without a
  legitimate source isn't something to fabricate. Used for the sidebar widget and known-card tiles
  (both represent a *card*, not a specific core, so there's no per-card artwork to decode anyway).
  **Per-core artwork is real, decoded from the card itself** — see below.

## Sidebar active-card/-core switcher (2026-09-24)

Owner: "I always want to know which card and core I am working with... visible on the sidebar and
easily swappable... considering the Cards UI does the heavy lifting when needed." A compact widget
between the brand and the nav list, always visible on every page: the current card's volume name
and the current core's name (`activeCore`, a new piece of app-wide state), with the same device-icon
glyph the known-card tiles use. Clicking it opens a small dropdown, not a full page:

- **Switch card** — every known card (mounted or recent), same list the Cards page's own tiles show,
  with a small dot marking whichever one is actually mounted right now.
- **Switch core** — every player core on the *currently open* card; picking one sets `activeCore` and
  opens that core's library directly (reuses `openCoreLibrary`, the same action a Cards-page card
  click already performs).
- **"Manage cards & cores →"** at the bottom jumps to the full Cards page — the heavy-lifting surface
  (Set as player, the detail panel, Show other cores) stays there rather than being duplicated in a
  small dropdown.

`activeCore` defaults to the first player core once a card's cores (and any manual-player overrides)
are known, and is preserved by id across a same-card refresh (`openFolder`'s own logic) rather than
being silently reset to the default every time. Verified live against a mocked Tauri backend: the
widget's empty state, the populated state after opening a card, the dropdown's card/core lists, and
switching core (sidebar updates, navigates to Library, pre-fills the right media-root path) all
confirmed working.

## Real per-core artwork: icon.bin and the platform banner (2026-09-24)

Owner noticed the core artwork/dev icon weren't real and correctly guessed it needed a specialised
decoder. New `tau_core::icon` module, two decoders sharing one implementation:

- `decode_icon_bin`: `Cores/<id>/icon.bin`, 36x36 monochrome, 16 bits per pixel, stored rotated 90
  degrees CCW — documented in the sibling `tau-alpha` repo's `analogue-pocket-dev` skill
  (`references/sd-packaging-assets.md`), sourced from Analogue's own SD-packaging notes. That
  description left two things ambiguous (which byte of the 16-bit pixel holds the brightness, and
  which rotation direction undoes the stored one), resolved empirically before trusting them:
  decoded the real shipped `alfatreze.TAU` icon four ways (no rotation, CW, CCW, 180°) and compared
  each pixel-for-pixel against `tau-alpha/assets/branding/author-icon.png` — the same emblem drawn
  by hand — using a throwaway Python prototype (render as PGM, convert with macOS's `sips`, view with
  `Read`). The 90°-clockwise render was an exact silhouette match; brightness turned out to be the
  **first** byte of each pixel pair (a plain byte offset, not a 16-bit read at all — the "upper byte"
  language in the source doc was about big-endian byte order, not a machine word's usual low/high
  split, confirmed by checking the raw byte range: values only ever spanned 0-255 as little-endian
  16-bit words, which would make no sense for a 0xFF00-is-full-brightness format).
- `decode_platform_image`: **a second, distinct asset** — `Platforms/_images/<platform>.bin`, 521x165,
  the *real* per-platform artwork, shared by every core on that platform (not a second copy of the
  small icon). Found only because the owner's follow-up ("the card is still showing the developer
  icon instead of the main core image") made clear the icon and the "main artwork" were never meant
  to be the same picture. Confirmed the same encoding applies (rendered the real shipped `tau.bin`
  banner and got a clean "TAUα" wordmark on graph paper, not noise) — but doing that surfaced a real
  bug the square icon case couldn't: the shared rotation math used `height` where it needed the
  actual stored buffer's row length, which only happens to equal `height` when width == height. Fixed
  and re-verified against both the icon and the banner before trusting either.

Both decode to a grayscale+alpha PNG (opaque white where "on", transparent elsewhere, so it composites
over any card background colour) using the `png` crate already in `tau-core`'s dependency list — no
new dependency needed. New `read_core_icon` (`card + core_id`) and `read_platform_image` (`card +
platform`) Tauri commands, both `Option`-returning (`None`, not an error, when the file doesn't
exist). 4 engine tests: each decoder against its own real shipped file (valid PNG, exact promised
dimensions/colour type, not blank) and each rejecting a wrong-sized buffer rather than misreading it.

Wired correctly this time: the big player-card's main art square shows the **platform banner**
(`platformImages`, cached by platform id since it's shared across cores, e.g. TAU and TAU
Diagnostic fetch it once between them); a small copy of the **core icon** (`coreIcons`, cached by
core id) sits next to the developer name, replacing the generic bracket glyph there, and in the small
"Show other cores" list. A core/platform with no file keeps the existing monogram/bracket-glyph
fallback rather than showing nothing. Confirmed working against a real card in conversation (the real
`HarpMudd.Mp3Player` icon rendered correctly next to its dev name, not just Tau's own).

## Cover images: `TIM1` decode and encode (2026-09-26)

Reviewed tau-alpha's latest work (image-format study B-284 and the meter-module design B-274/B-294)
against this project's plan and wrote up a revised cross-project sequencing in
`docs/IMPLEMENTATION_PLAN.md` — cover images are ready to build now (a final format decision plus a
real tool already producing real files); meter presets are fully designed on tau-alpha's side but not
real yet (only mid-M0 of its own build order) and are tracked, not started, in
`docs/FIRMWARE_SYNC.md`'s new "Watched interfaces" section, to avoid repeating the two fixture-vs-
reality bugs already recorded there.

Built the cover-image half: new `tau_core::image` module. `decode_tim1` reads every payload shape
real tooling can produce (`rgb565`; `palette` at 8/6/4 bits per pixel, matching `tau_image.py`'s own
bit-packing bit for bit) into plain RGB8. `encode_cover_pal256`/`encode_pal256_bytes` produce the
newly decided default (`IMAGE_FORMATS.md` D-I01/D-I02, 2026-09-26: palette-256, 128 px on the long
side, proportional scale, no crop or letterbox) from a real JPEG or PNG source cover — own
from-scratch median-cut quantizer plus Floyd-Steinberg dithering and a plain Lanczos3 resize, since
the container format is the only shared contract, not the Python tool's exact quantizer output.
Three new dependencies, each measured before adding (`docs/DEPENDENCIES.md`): `zune-jpeg` (one
transitive crate, pure Rust) for JPEG source decode, reusing the existing `png` dependency for PNG
source decode; `resize` (`default-features = false` to drop its default `rayon` thread pool, not
needed for a single small cover) plus `rgb` (its own pixel-type dependency, needed directly to name
`RGB8` in this crate) for the resample step.

Verified against a real `.timg` file copied from a real album on tau-alpha's own card backup
(`testdata/images/README.md`, hash-verified) — decoded pixel values cross-checked against
`tau_image.py`'s own decoder, not invented from the format description. The encoder is round-tripped
through the same decoder against a real source JPEG (`testdata/images/cover455.jpg`, one of
`IMAGE_FORMATS.md`'s own comparison-table covers). 6 new tests, `cargo test --workspace` at 71 passing
(up from 65), `cargo clippy --all-targets` clean for this module.

**Honestly unfinished at the time:** no UI wiring, no Sync-plan option to write the sidecar, no
thumbnail shown anywhere. — carried over from tau-alpha's own status, not something this side
controls — *(superseded 2026-09-27: tau-alpha v0.5.0 ships the firmware reader, cover data slot 7; the
fast cover is hardware-confirmed)*. Originally: no firmware reader existed and no slot was assigned.

## Cover-sidecar writing wired into Sync (2026-09-26)

Closed the first half of the "Next" item above: `art_sidecar_pal256` is a new `PlanOptions` field
(default off, same shape as the existing `embed_covers`). `plan`/`plan_with_layout` detect one
`ArtSidecarItem` per **album folder** (not per track — a shared cover only needs encoding once,
matching `tools/sync_media.py --art-variants`'s own convention) whenever a discovered cover exists;
the destination path and the cover's SHA-256 are folded into the plan token, so a changed cover
invalidates a stale plan the same way an embedded-cover change already does. `execute`/
`execute_with_mirror` re-verify the cover hasn't changed since the plan, encode with
`image::encode_pal256_bytes`, write via the same durable-write helper the index uses, then read the
result back through `image::decode_tim1` before counting it — write-then-verify, the same discipline
every other write path here follows. New `SyncReport::art_sidecars_written` field.

Wired end to end: `tau-cli` gained `--art-sidecar`; the Tauri `plan_sync`/`execute_sync` commands and
`SyncPlanView` carry the count through; the Sync screen has a second checkbox next to "Add folder
cover art", with an inline note (originally "no firmware reader exists yet"; updated 2026-09-27 to say v0.5.0+ cores show it), and the plan-review line shows "· N art sidecar(s)" when non-zero. Verified
live in a browser against a mocked Tauri backend (checkbox toggle changes the mocked `plan_sync`
response, plan card renders the count and correct singular/plural). New engine test
(`art_sidecar_is_planned_once_per_album_and_written_verifiably`, against a real source JPEG) confirms
one sidecar for a two-track album, not two, and that the written file decodes back to 128×128.
`cargo test --workspace`: 72 passing. `npm run check`: 0 errors. `cargo clippy --all-targets`: clean
for every file this touched (collapsed three new nested-`if`s into `if`-let-chains, matching the
2024-edition style already elsewhere in the crate).

**Still open at the time:** no thumbnail is decoded and shown anywhere in the UI yet (Library/Cards).

## Cover preview: decode-and-show in the Sync plan review (2026-09-26)

*Integration note 2026-10-02: the Sync page this preview lived on was retired by the Library workbench. The engine pieces (`image::*`, `preview_art_sidecar`, `SyncPlanView.art_sidecar_previews`) are intact; the preview button has no surface until the Library review sheet gets one.*

Closed the "decode and show" half of the original plan. Rather than a Library/Cards thumbnail grid
(the Library screen is a flat, virtualised 12,000+-row track table with no album grouping at all —
not a natural fit, and a separate, already-tracked future item), the real point of contact is the
Sync plan review itself, right where the user is deciding whether to write these files: each planned
`art_sidecar_previews` entry gets a lazy "Preview" button (no eager thumbnail loading for a large
batch, same precedent as the Settings screenshot gallery) that decodes the *exact* pal256 quantizer
output the real write would produce and shows it inline.

New `tau_core::image::{rgb8_to_png, decode_tim1_to_png, preview_pal256_png}` — the same "decode
straight to PNG bytes" convention `icon::decode_icon_bin`/`icon::decode_platform_image` already
established, so a UI that can't render `TIM1` doesn't need to. New Tauri command
`preview_art_sidecar`; `SyncPlanView` gained `art_sidecar_previews` (folder name + cover path per
album, not the full per-track item list). Verified live in a browser against a mocked backend: two
mock albums, clicking "Preview" on one renders its thumbnail while the other stays lazy.

**A real bug found and fixed by this step's own tests, before it shipped further:**
`encode_pal256_bytes` was not deterministic — two calls on the exact same input byte-for-byte
produced two different (each individually valid) `TIM1` files. Root cause: `quantize_pal256`'s
median-cut palette build iterated a `HashMap` directly, whose iteration order depends on a
per-instance random seed (confirmed: Rust's default hasher reseeds per `HashMap::new()` call on the
same thread, not just once per process), not only on its contents. Fixed with one `sort_unstable()`
on the collected histogram before quantizing, making the rest of the pipeline a pure function of the
pixel data. Caught by a new test that specifically encodes the same real cover twice and compares
byte-for-byte (`encode_pal256_bytes_is_deterministic_across_repeated_calls`) — added because the
preview-matches-a-direct-encode test kept failing intermittently until the real cause was traced,
not assumed.

`cargo test --workspace`: 75 passing (up from 72). `npm run check`: 0 errors.
`cargo clippy --all-targets`: clean for every file this touched. (Also ran clippy on `src-tauri`
directly for the first time this session — found 2 pre-existing `too_many_arguments` findings on
`execute_sync`/`execute_core_move`, unrelated to this change: both already exceeded the default
7-argument threshold before today, `src-tauri` was simply never part of the workspace's own
documented "clean" claim. Not fixed here, flagged for whoever picks up that cleanup.)

## Playlist path pickers and page extraction (2026-09-26)

*Integration note 2026-10-02: the pickers were ported; the page extraction (`CardsView`/`SyncView`/`CompareView`) was deliberately not. See the integration section.*

Closed both remaining "Known issues" wiring gaps in one pass.

**Playlist pickers.** `output` (the export destination) is a real host filesystem path, so it got a
native save-dialog `Choose` button (`@tauri-apps/plugin-dialog`'s `save()`, filtered to `.m3u`,
mirroring `chooseFolder`'s existing cancel-returns-null precedent). `renameNewFile`/`createFile`/
`importDestFile` are filenames *within* the already-chosen media root, not arbitrary host paths — a
save dialog rooted anywhere would let a mistaken pick land outside it — so those three instead got a
shared `<datalist>` populated from the folder's own already-scanned `result.playlists`, no new backend
command needed (the cheaper path the scoping pass identified: the data was already there). Free typing
for a brand-new name still works alongside the suggestions.

**Page extraction.** Cards, Sync and Compare Cores were the last three inline pages in `App.svelte`,
per its own "Known issues" note. Extracted as `CardsView.svelte`, `SyncView.svelte`,
`CompareView.svelte`, following the exact `BackupView.svelte` pattern (props in, callback props out,
no internal Tauri calls) already used by seven other views. Behaviour-neutral by construction — same
markup, same bindings, same handlers, just moved. One real thing found and fixed doing this: Compare's
locally-scoped `<style>` rules (`.comparison`, `.copy-plan`, `.move-review`, …) had to move to
`CompareView.svelte` too — Svelte's per-component CSS scoping never applies a `<style>` block's rules
to another component's markup (the exact class of mistake `App.svelte`'s own comment already warns
about for `.jobs-panel`/`.settings-card`/etc.), caught immediately by `svelte-check`'s
`css_unused_selector` warnings rather than shipped silently unstyled.

**A real, pre-existing UI redundancy found while verifying this live, not fixed (out of scope for a
behaviour-neutral extraction):** reviewing a core copy shows *two* confirmation surfaces at once —
an inline `.copy-plan` card inside the Compare page itself, and a separate full-screen `.move-review`
modal layered on top of it (both gated on the same `coreCopyPlan`). The modal visually covers the
inline card, so this isn't a live bug (nothing is double-clickable), but the inline card's own
"Confirm and copy" button is dead markup the instant a plan exists, since the modal always appears at
the same time. Confirmed by screenshot during live verification. Worth deleting the inline `.copy-plan`
card in a future pass — the modal is the one real confirmation flow (it's the only one offering the
move option) — but that's a product decision, not a mechanical refactor, so left as-is here.

Verified live in a browser against a mocked Tauri backend: Cards (player-core grid, other-cores list,
detail panel), Sync (plan review including the art-sidecar preview built two commits ago), and Compare
(comparison result, the copy-plan card, and the move-review modal) all render and behave identically to
before extraction. Playlist datalist suggestions confirmed populated from real scanned filenames via a
direct DOM query, not just visual inspection. `cargo test --workspace`: 75 passing (unchanged, this was
a frontend-only pass). `npm run check`: 0 errors, 0 warnings.

## Meters: UI-structure scaffold, synthetic schema (2026-09-26)

*Integration note 2026-10-02: the Meters entry is labelled **Meter Lab** and sits in the main menu, below Playlists (it first went under Tools & settings, then moved out).*

Owner decision on how to start meter work given tau-alpha's instability (active hardware bug-hunting
that same day, M0 built but uncommitted on their side, no tagged release containing a real
`meters_schema.json`): **scaffold the UI structure and preview plumbing against a synthetic schema
now; swap in the real one once tau-alpha tags a release.** Zero dependency on their churn, zero rework
risk — this is pure frontend, no Tauri command, no engine code, nothing written anywhere.

New `ui/src/lib/meters/schema.ts`: `MeterSchema`/`MeterParam`/`MeterPreset` types mirroring
`docs/METER_MODULE_SPEC.md` section 4's real manifest shape field-for-field, so swapping in the real
`meters_schema.json` later is a data change, not a UI rewrite. Three synthetic meters (`winamp_bars`,
`winamp_scope`, `chladni`) — not arbitrary placeholders: their parameter shapes are drawn from
tau-alpha's own real, hardware-shipped `wviz_bars_cfg_t`/`wviz_scope_cfg_t` fields per that project's
audit trail, so the editor and preview exercise a realistic shape. Every placeholder is labelled as
such, loudly, in both the code comments and the on-screen UI copy — this is a scaffold, not a feature.

New `ui/src/lib/MetersView.svelte`: a meter list (cost-class chip per meter), a generated parameter
editor (range/checkbox/select per `param.type`, honouring `when` clauses to show/hide, e.g. "Peak fall
style"/"Peak hold" only when "Peak cap" is on), a preset dropdown that snaps to `CUSTOM` the instant any
value is hand-edited, and a Reset-to-template action. New `ui/src/lib/meters/MeterPreview.svelte`: a
`<canvas>` animation loop driven by synthetic (not real) audio-level data, dispatching by which
parameters a meter declares (`bands` → bar meter with attack/release easing and an optional peak dot;
`smooth`/`trail` → scrolling scope with fade; otherwise → a generic reactive placeholder) — explicitly
not tau-alpha's real preview stack (`METER_MODULE_SPEC.md` section 7's `tau_fb.js`/`tau_theme.js`/
`tau_audio.js`/`tau_ballistics.js`, which doesn't exist to vendor yet), captioned as such on screen, but
real enough that the editor and preview are genuinely live and interactive.

New "Meters" nav entry (labelled **Meter Lab** since 2026-10-02). Verified live in a browser: switching meters preserves each one's own
independent parameter state, toggling "Peak cap" off correctly hides its two dependent params and
removes the peak dot from the animating preview, and all three meters' distinct preview shapes (bars,
scope, rings) render and animate correctly. `npm run check`: 0 errors, 0 warnings.

## Firmware/app update feature: design, then connection detection + card icon (2026-09-26)

*Integration note 2026-10-02: the detection described here (`connection_kind`, `pocket`/`usb_storage`/`other`) was merged into the workbench's `device.rs` `detect_connection` (`direct_usb`/`card_reader`/`unknown`); the hardware-verified USB-descriptor match is kept, the duplicate command is gone. The icon swap is on the sidebar card only.*

Owner asked for a firmware upgrade feature (both a Tau Omega self-update check and browsing/
installing Tau Alpha core releases by channel/build), a transfer-safety warning for USB-connected
Pocket writes, and a connection-aware card icon — designed first with the `design-system` skill
(new pattern extending the existing dark-workbench system, not a new visual language) before any
code: [`docs/FIRMWARE_UPDATE_SPEC.md`](FIRMWARE_UPDATE_SPEC.md). Real research grounded the design
rather than guessing: Analogue's own cached developer docs give a hard ~700 KB/s–1 MB/s figure for
USB SD Access mode, and the Pocket's own on-device screen (read directly, with it connected) states
"<10MB suggested" — the spec's warning threshold. Scope and data-source decisions (two separate
update targets; GitHub releases API, a first network capability for this app) were confirmed with
the owner before writing anything.

**Built and hardware-verified this pass: USB connection detection + the card icon swap** — the
smallest, most self-contained piece, no network access, chosen deliberately as the starting point.
New `src-tauri` command `connection_kind(path)`: resolves a path's whole-disk BSD identifier via
`diskutil info`, and if its protocol is USB, walks `ioreg -l -w0`'s registry tree to the disk's
ancestor USB device and matches its `idVendor`/`USB Product Name` against the real Analogue Pocket
descriptor. That descriptor isn't published anywhere by Analogue — found empirically by reading
`ioreg` directly against the owner's actual mounted Pocket (idVendor `0x04D8`/Microchip Technology,
product name `"Analogue Pocket"`), with a real contrasting device (a CalDigit USB3 card reader, also
attached at that moment) confirming the match is discriminating, not just "any USB device."

**A real parsing bug was found and fixed by testing against the real device, not by inspection:**
the first implementation matched `ioreg` lines with `.trim()` then exact-string equality — but
`ioreg`'s own tree-drawing `|` characters aren't whitespace, so `.trim()` left a leading `|` on every
property line and the equality check silently matched nothing, on every single property, the entire
time. Caught immediately because the real-hardware test failed while the synthetic unit test (whose
fixture happened not to trigger the bug) passed — exactly the class of gap real-artifact testing
exists to catch. Fixed with `.contains`/`.split_once` instead of exact equality. Two `#[ignore]`d
regression tests lock in both real cases (`cargo test --features tau-core/serde -- --ignored`, needs
real hardware attached): the genuine Pocket detected correctly, and a real, differently-branded USB
storage device (a Raspberry Pi Pico in mass-storage mode) correctly *not* misdetected as one.

New `CardIcon.svelte` (Pocket glyph / a new generic SD-card glyph / the existing fallback for
unknown — still no Analogue logo, same trademark-avoidance constraint as before), wired into both
the sidebar active-card widget and the known-card tiles, fetched lazily and cached per path like
`coreIcons`/`platformImages` already are. Verified live in a browser against a mocked backend: two
known cards with different mocked connection kinds render visibly different icons.

`cargo test --workspace`: 75 passing (unchanged, this was `src-tauri`-only). `src-tauri`'s own test
suite (not previously run standalone this session): 3 passing including both hardware-gated tests.
`npm run check`: 0 errors, 0 warnings. `cargo clippy` clean for every file this touched (2
pre-existing, unrelated `too_many_arguments` findings in `src-tauri` noted, not fixed, same as
before).

**Not built yet:** sections 3a (Tau Omega self-update), 3b (the Firmware screen: per-card version
detection, channel/build picker, browsing GitHub releases), and 3c (the transfer-safety banner
itself, threaded through Sync/Backup/Package/Core-copy) — all still design-only in the spec, next in
line per the owner's own chosen build order.

## Library workbench, and the integration of two parallel sessions (2026-09-30 / 2026-10-02)

**Why this section exists.** Two sessions on two accounts worked from the same commit (`bd43af5`)
without seeing each other. One built the **Library workbench** (19 commits, 2026-09-30, branches
`claude/exciting-bell-emz8il` and `claude/jolly-meitner-jwdzwx`, identical). The other built the
Cards/Sync/Compare page extraction, the Meters scaffold, playlist pickers and the firmware-update
design with USB connection detection (3 commits, 2026-09-26, branch `omega-cards-meters-firmware`,
also on local `main` until merged). The Library workbench is the key work and is the **base**; the
other session's work was ported onto it as `integration/workbench-base`. Nothing was lost: every
original commit is still on `origin`.

**What the Library workbench is** (full design: [`LIBRARY_WORKBENCH_PLAN.md`](LIBRARY_WORKBENCH_PLAN.md);
build status table in its section 12): one card-centred screen replacing the old *Sync library* and
*Library* screens. The card's music on the right, a folder on this computer on the left, every add,
removal and tag/cover edit staged in a single **Pending changes** list, nothing touching the card until
**Start sync**, one review sheet (adds/updates/removals/edits, free space after, time estimate, the
slow-connection warning), live progress with measured speed and cancel, then a result and a **Sync
history** page. Engine: `tau-core` `workbench.rs` (album listing, selection planning, removal),
`changes.rs` (combined change sets), `tagedit.rs` (ID3v2.3/2.4 and FLAC tag and cover editing on the
card copy only, written to a temp name, read back, then renamed), `journal.rs` (change-set journal and
history), `cover.rs` (`extract_embedded_cover` for thumbnails). Shell: `src-tauri/src/device.rs`
(volume auto-detect, connection detection), workbench commands and preferences in `main.rs`.
UI: `Workbench.svelte`, `HistoryView.svelte`, `LibrarySettings.svelte`, `VirtualList.svelte`, a
dev-only Tauri mock (`dev-mock.ts`) and `ui/scripts/*.cjs` browser checks. Owner decisions D1
(tag/cover edits on the card copy only) and D2 (removal preference: back up, ask, or just remove;
default back up) are recorded in `SAFETY_RULES.md`. Review and usability material:
[`LIBRARY_UX_REVIEW.md`](LIBRARY_UX_REVIEW.md), [`usability/`](usability/) (**simulated** personas, not
real users, so treat their findings as a checklist, not evidence of demand).

**What was ported onto the workbench from the other session** (each its own commit):

| Ported | Notes |
|---|---|
| Backup/journal "outside the card" fix | Not from the other session: found while integrating. Four checks compared an unresolved path with the canonicalised card root, so on macOS (`/var` vs `/private/var`) a backup or journal could land inside the card. Shared helper `sync::backup_is_inside`; four `tau-core` tests that had been failing on macOS now pass. Linux CI had masked it. |
| Pocket confirmed by its real USB descriptor (macOS) | Merged into the workbench's `device.rs` (`usb_disk_is_pocket`: vendor `0x04D8`, product name "Analogue Pocket", found empirically 2026-09-26). The workbench's name-based guess stays as the fallback and as the Windows/Linux path; a name match alone no longer produces a "direct USB" verdict on macOS if the descriptor disagrees. The two `#[ignore]`d live-hardware tests moved to `device.rs`. |
| Card icon | `CardIcon.svelte` on the sidebar active card, driven by `detect_connection` (`direct_usb` → handheld, `card_reader` → SD card, `unknown` → handheld). |
| Playlist export "Choose" and name suggestions | Unchanged from the earlier session. |
| Meters scaffold | `MetersView.svelte` and `meters/`, now in the main menu, below Playlists. Still a synthetic schema, still waiting on a tau-alpha tagged release with a real `meters_schema.json`. |
| Opt-in cover sidecar | New checkbox in the Library review sheet, remembered per card. The workbench had hardcoded `art_sidecar_pal256: false`; the engine already honoured it. |

**Deliberately not ported:** the `CardsView`/`SyncView`/`CompareView` extraction. The workbench retired
the Sync and Recent-jobs pages and keeps Cards and Compare inline in `App.svelte`, so the menu stays as
the Library design has it. The `plan_sync`/`execute_sync` commands and `SyncPlanView` still exist in
`src-tauri` (and the cover-preview command `preview_art_sidecar`) but no page calls them now; the
cover preview in the Sync plan review therefore has no surface until the Library review sheet gains
one (not built).

**Known gaps and open items after integration**
- `connection_kind` (the earlier session's `pocket`/`usb_storage`/`other` command) was **not** carried
  over; `detect_connection` (`direct_usb`/`card_reader`/`unknown`) is the single detector.
- The transfer-safety warning (spec section 3c) is built for the Library review sheet only (10 MB
  threshold, same figure from the Pocket's own screen). Backup, Packages and Core-copy review cards
  have none.
- Tools & settings pages (Compare cores, Backup, Packages, Problems) keep their older wording.
- The workbench's own behaviour script (`ui/scripts/workbench-test.cjs`, documented as 122 checks)
  needs Playwright and was **not** run during integration; the integration was checked with
  `cargo test --workspace`, `npm run check` and a live click-through against the dev mock.
- Real hardware: the workbench's write paths (sync, removal, tag edits) and the new USB-descriptor path
  in `device.rs` have not been exercised on a real card since integration. `TEST_PLAN.md` item 5 lists
  the runs.
- `cargo fmt --check` reports pre-existing formatting drift; `cargo clippy` has the two known
  `too_many_arguments` findings in `src-tauri`.

## Correctness pass, cache experiment and safe eject (2026-10-02)

Found while integrating: a macOS hang report (a 71 s freeze) led to a performance and card-safety audit
(`PERFORMANCE_AUDIT.md`, three passes including a ledger red-team). Built so far, all on
`integration/workbench-base`, `cargo test` 117 in `tau-core` and 129 browser checks passing:
- **Freeze fixes:** covers read only the tag region (not whole files); every command except `cancel_job`
  runs off the window's main thread; one card write at a time (try-lock, a second is refused with a message).
- **Correctness:** cover-embedded copies are now actually verified (the old check could never fail); names
  differing only by case collide; execute refuses a run that cannot fit, counting whole clusters
  (`InsufficientSpace`, code 51); the index swap keeps `.tau-library.tdb.prev` and a confirmed sync recovers
  an interrupted swap; art sidecars are written temp, verify, rename; our own stale temp files are swept;
  album removal is two-phase (verify and back up everything in one pass, then delete) with a backup-space
  check.
- **No-cache verification and safe eject:** see `PERFORMANCE_AUDIT.md`, "Cache experiment and safe eject".
  `eject_card` and `readback_status` commands; the completion dialog asks for an eject.
- **Card space and sync bar** ([`CAPACITY_BAR_SPEC.md`](CAPACITY_BAR_SPEC.md), built): per-core and other-data breakdown, projected change before sync, a Details side panel. `card_breakdown` engine and command; 145 browser checks. Start sync now starts straight away unless there is a removal or the slow direct-USB warning to acknowledge (owner decision D3, `SAFETY_RULES.md`); covers are always embedded and the small cover file always written, and a cover that cannot be embedded warns instead of failing the sync. The sync progress now lives in the top bar (text area, progress bar, Cancel sync) with a circular progress per album, and a finished sync is a toast, not a dialog. The bottom Pending changes area is gone: the staged list lives in the Details panel as a plain list, Start sync and Clear all sit in the bar. Also fixed: UTF-16 ID3 tags read as a blank byte-order mark (266 of 341 albums in a real library listed with no title or artist, and the index written for them was blank); `decode_id3_text` now follows the Python reference, checked on all 5,202 real MP3s with zero differences. An index built before the fix needs a re-sync to refresh.
- **Ledger built** (`crates/tau-core/src/ledger.rs`, host side in `src-tauri/src/ledger_host.rs`): scan cache, copy provenance (skip an unchanged copy), canary re-hash, "Forget what the app remembers about this card" in the connection menu; Refresh tooltip shows files checked/read. Never influences deletion, overwrite or verification.
- **Not built:** the per-volume I/O governor, hash-while-copy for
  plain copies, the Library fit bar counting clusters, FAT-unsafe names (needs a decision with tau-alpha).
- **Hardware not yet exercised:** all of it. `TEST_PLAN.md` item 5 now lists the eject and read-back runs.

## Safety and UX baseline

- Source media is never edited by sync, cover, playlist, or duplicate workflows.
- Writes use plan → review → confirmation → verification; destination index writes last.
- Move requires a verified external backup and separate deletion confirmation.
- Problems and diagnostics are read-only.
- New screens use text status in addition to colour, native controls, visible focus, keyboard operation, and status messages. Target: WCAG 2.2 AA; runtime testing is still required before any compliance claim.

## Model guidance

- Use GPT-5.6 Luna at low reasoning for contained UI, docs, simple tests, and small adapters.
- Use GPT-5.6 Terra at low reasoning for cross-cutting Rust/UI safety workflows, multi-file refactors, and feature integration.
- Escalate reasoning only for failed attempts, ambiguous firmware formats, or high-risk card-write logic.


## Appearance scaffold (2026-10-02)
New **Appearance** page (nav, under Meter Lab) and engine `crates/tau-core/src/assets.rs`: edits up to 4 extra themes
(Dark + Light, 18 colour roles, background brightness), checks them with the firmware's own contrast rules (text on every
panel and on the background ramp behind all 19 device accents; Light accent on panel), shows each colour as RGB565-snapped,
opens an existing `tau-assets.bin` (every CRC verified) and saves one to a file the user picks, then reads it back.
- **Verified against a real artefact:** the writer's output is byte-identical to `tools/tau_assets.py pack` for the
  `sunset` example (fixtures in `crates/tau-core/testdata/assets/`, produced by that tool); contrast ratios match its report
  to 0.01; every byte flip and truncation of the file is refused. New error codes 52 (invalid theme) and 53 (bad file).
- **Not built:** installing to a card (needs the reviewed card-write flow and your approval), the `METR` meter-preset
  section (opening a file with one drops it on save, and the page says so), Figma import (no real `Tau Theme` variable
  collection exists to check an importer against), accent colour and live Pocket mode/theme selection (those are on the device).
- **Firmware status:** the container is documented as not yet read by a Pocket in its own doc; an installed file's `Info > THEME FILE` row is the proof to capture.

### Appearance install to a card (2026-10-02)
`tau_core::assets::{plan_install, execute_install}` and host commands `appearance_plan_install` / `appearance_install`; Appearance page button
"Install on <card>…" opens a review (themes, destination, what it replaces, which cores read it) and nothing is written until Install.
Order: confirmation token, refuse a backup inside the card, recover an interrupted install, re-plan and compare (card changed since review is refused),
back up the file it replaces (unless backups are off in Settings > Library), write `.tau-assets.bin.tmp`, read back through the cache-bypassing path and
require it to parse to the same bytes, swap in keeping the old file until the new one is in place (`sync::swap_in_file`, shared with the index swap),
read the result back. Holds the card write lock. 9 engine tests (install, replace with backup, unreadable existing file, wrong token / changed card /
unsafe backup, interrupted install, bad folder, no core asks for the file) and 4 browser checks.
- **Real-card read-only run** (ignored test `real_card_plan_is_read_only_and_finds_the_readers`, asserts the card is unchanged): found the three Tau cores
  (`tau`, `tau_diagnostic`, `tau_dev_67`) each already hold a 351-byte `tau-assets.bin` with one theme (SUNSET) **and a METR section**, which an install replaces
  without carrying METR over; the plan warns about exactly that. Cores that do not declare the slot (all non-Tau cores) are reported as ignoring it.
- **Not done:** an approved real write to a card and the Pocket reading it. Until then the format is as unproven on hardware as `THEME_FILE_FORMAT.md` says.
- **Limits:** writes `THEM` only (METR is dropped, with a warning); no "remove theme file" action yet.

**Real write, 2026-10-03 (owner-approved, `tau_dev_67` only).** Ran the real install path (ignored test `real_card_install_changes_only_the_theme_file`) against
`/Volumes/Pock/Assets/tau_dev_67/common`, theme OMEGA TEST, backup to `~/Downloads/tau-omega-card-backups/<plan id>/`. Result: the 351-byte SUNSET+METR file
(sha 9ac429e1...) was backed up byte-identical, the 144-byte file (sha 15c5d571...) was written and read back, no temp or `.prev` file left, and a before/after
walk of the whole card's `Assets` and `Cores` showed nothing else changed. **Real bug found:** macOS left a 4 KB AppleDouble `._tau-assets.bin` beside the file on
the exFAT card (SAFETY_RULES 7 says remove them; the install did not). Fixed (the install now removes `._` siblings of the three names it used), the stray was
removed from the card, and a second real run left nothing behind. The sync path has the same gap for the files it writes (`sync.rs` only skips `._*` when
reading); not fixed yet. **Still to do:** boot the Pocket and confirm `Info > THEME FILE` reads `1 LOADED` and the theme is listed (owner).

**Hardware confirmation, 2026-10-03 (owner-reported).** After the real write above, the Pocket loaded the theme: OMEGA TEST was available and `Info > THEME FILE` read
`1 LOADED`. So the `THEM` section Omega writes (byte-identical to tau-alpha's tool) is accepted by the firmware reader on real hardware, the first time this has been
shown. Not captured as an image; the installed file itself is `testdata`-worthy (144 bytes, sha 15c5d571...) and still sits on `tau_dev_67`.

**`._*` cleanup in sync (2026-10-03).** `sync::sweep_appledouble(media_root)` removes macOS AppleDouble stubs (regular files named `._*`, at most 64 KiB, so a
real file that happens to start with `._` and is larger is kept) from the Tau media root. It runs after `execute_with_mirror`, `execute_core_move` (source side
too) and `execute_changes_with` (the workbench), on success and on failure, and not when the confirmation token was refused (nothing was written then). It also
removes orphans left by deletions. Errors are ignored by design: housekeeping never fails a run. Two tests (the sweep itself; a confirmed sync removes a planted
stub while a refused one leaves it). **Not covered:** `package::execute_install` (writes across `Cores`/`Assets`/`Platforms`, a wider tree than the media root) and
the standalone playlist writers. **Unverified on a real card:** the tests use planted stubs; whether the Pocket card shows no `._` after a real sync is the next
real-card check (TEST_PLAN: look for `._*` under `Assets/<platform>/common` after a sync).

**Real-card check of the `._*` cleanup (2026-10-03, owner-approved, `tau_dev_67` only).** Ignored test `real_card_sync_and_remove_leave_no_appledouble_stubs`
ran the app's own path: add one real 2.1 MB MP3 album ("Omega Sweep Test") with covers/sidecar options on, then remove it again (backup to
`~/Downloads/tau-omega-card-backups`). Result: 0 `._*` files before, after the add, and after the removal; a before/after listing of the card's whole
`Assets` and `Cores` (excluding the rewritten index) was identical; `tau verify` on the rebuilt index says valid. **Caveat:** I did not run it without the fix,
so I cannot say macOS would have left stubs on this particular write (the theme install's rename did). The result shows the sync and removal paths end clean.

### Send diagnostics (2026-10-03)
Built per `DIAGNOSTICS_COLLECTOR.md` (see its "As built" section): `tau_core::diagnostics`, `diag_read`/`diag_zip`, a Send diagnostics page under Tools & settings.
Read-only on the card, zip written outside it, no track names, no other cores' settings. Tests: 5 engine, 4 browser, one ignored real-card test
(`real_card_diagnostics_read_and_zip_without_touching_the_card`) that passed on the owner's card. Open: `tau diag` CLI, an owner trial of the zip.


## 2026-10-09: adaptation steps A and B (Tau's release layout)

- New `tau_core::cardlayout`: one place for a core's declared platforms, `media_platform` (platform picked by the `tau-library.tdb` slot's bits [25:24]), "platform used by another core in any position", and "another core still reads this file from `common/`".
- `Core`/`CoreView`/`BuildIdentity`/`CoreRef` carry `platforms` and `media_platform`; library index status, the post-install library and data-slot checks, the card breakdown, and every UI media root now use the media platform (a Preview or Dev core reads `Assets/tau/common`).
- A: removing a core keeps `Assets/<p>` for every platform another core lists in any position; a dev/preview platform goes with its last core.
- B: a manifest's obsolete paths are acted on only inside the core's own areas (its `Cores/` folder, `Assets/<platform>/<core>/`, platform files nobody else uses) or for a build file moved out of `common/` that the package now owns and no other core reads. Anything else is left alone with a caution; same filter in `compat::check_card`.
- Tested on unit fixtures and the five packages built with Tau's own tools (`tests/new_layout.rs`: removing each core from a five-core card). Still to do: C-E.

## 2026-10-09: adaptation step C (channels and zip choice)

- `release_check::evaluate_for_core`: with the installed core's id, only releases that carry that core count (manifest `core_id` or `replaces` when the release's manifest is known, else the zip name `<core id with _>_<digit...>`, so `alfatreze.TAU_` never matches `TAU_Diagnostics_`/`TAU_Preview_`). A Stable user is no longer offered the Preview core as an Update; newer releases of other channels come back as `others` (information; installing one adds a separate core). Preview updates stay on Preview; a Stable release that overtakes it is reported in `others`.
- Same-day builds without a manifest are ordered by `core.json`'s full version (`0.7.0-dev.385` before `.386`). Channel is read from the version (`X.Y.Z` Stable, `-dev.` Dev, other suffix Preview), else from the core id.
- `compat` parses package `replaces`; the install plan suggests (never performs) removing replaced cores and `alfatreze.TAU DEV NN` builds. Diagnostics zips are recognised case-insensitively (old `TAU_DIAGNOSTIC`, new `TAU_Diagnostics`).
- Host: every Tau-family core on the card (`alfatreze.TAU` prefix) is checked, not only shortname `TAU`; the first with an Update wins. Checksum filtering uses the chosen release's own `SHA256SUMS.txt`. Banner shows `others`.
- Tested on constructed release lists (7 new unit tests) and a plan test for `replaces`. Not yet against a real published manifest (none carries `replaces` yet). Next: D.

## 2026-10-09: adaptation step D (pairing, ordering, display)

- Pairing: `pair_status_with` also checks the ROM's `TAUFWNEED` against the manifest package's `bitstream_features`; a missing feature is `PairStatus::MissingFeature`, refused like a CORE_VERSION mismatch (verdict Mismatch in the plan, Fail in the post-install check). Judged only when both sides state them; a manifest without `bitstream_features` (the current Tau packages) is not refused.
- Same-day pre-release builds without a manifest are ordered by `core.json`'s full SemVer (`0.7.0-dev.385` before `.386`), then by date.
- The manifest's `source` and per-package `rom_version` are parsed; an update's reasons now say "Firmware <stamped version>" and warn when the release was built from a dirty tree.
- The settings viewer takes persisted-id names from the newest cached manifest's `persist_registry` (new command `persist_names`), falling back to the built-in table.
- Tests: 5 new unit tests (feature refusal, notes, ordering, persist names). Still open: E (settings migration, uninstall by owned entries); real manifests with `bitstream_features` do not exist yet.

## 2026-10-09: adaptation step E (settings migration, uninstall that keeps your data)

- `tau_core::settings_migrate`: copies `Settings/<old core>/Interact/_core/interact_persist.json` to the replacing core (a manifest package whose `replaces` names the old core) only when `persist_changed_since` shows no id changed meaning since the old build (identified by hash). Refuses with the reason otherwise (unknown build, changed ids named from the registry, no manifest, destination already has settings). Plan -> token (covers the source bytes) -> execute with read-back verification -> rollback that removes only what it created. The old file is never touched. UI: "Carry over saved settings?" after an install that superseded a non-test core.
- `remove::plan_remove_with(card, core, keep_media, docs)`: with `keep_media` (the UI default, a checkbox), removing a core on a platform nobody else uses deletes only its own files (`Cores/<id>`, `Assets/<platform>/<id>`, plus the old-layout owned files in `common/` that the installed release's layout lists and no other core reads); the library, music, covers, theme file and platform files stay (`RemovePlan.media_kept`). `plan_remove` (whole-platform removal) is unchanged for callers that want it.
- Tests: 3 migration tests (copy + rollback, refusals, stale source), 1 removal test. Not yet run on a real card (use CARDWRITE; nothing here writes without a confirmed plan).
- This completes the adaptation plan A-E from `RELEASE_SYSTEM_IMPACT_2026-10-08.md`; open: a real card proof of E, and real published manifests carrying `replaces` and `bitstream_features`.

## 2026-10-10: CARDWRITE proof of step E, prepared

- `crates/tau-core/tests/real_card_e.rs` (ignored, refuses any volume not named `CARDWRITE`): modes `snapshot`, `remove-plan`, `remove-keep`, `remove-all`, `migrate`. `migrate` plants and removes its own namespace (`alfatreze.TAU_OMEGA_E_OLD/NEW`) and asserts the card is unchanged afterwards; checked on a throwaway folder named CARDWRITE. The `remove-*` modes need `alfatreze.TAU` installed first (the existing `real_card_install_run`).
- CARDWRITE as mounted holds the SD-write research content (`alfatreze.CARDWRITE02`, platform `cardwrite`, `Test Album`, `._` stubs, 69 files in the snapshot): none of it is in any test's namespace. Read-only snapshot and install plan taken; nothing written to the card.

## 2026-10-10: step E proven on the real CARDWRITE card

Install of the real Stable zip (alfatreze.TAU 0.6.0, old layout) with all post-install checks passing; `remove-plan` (keep-media: `Cores/alfatreze.TAU` + `Assets/tau/alfatreze.TAU` only, 10 files; whole-platform: 15 files), `remove-keep` (planted library and media files byte-identical afterwards), reinstall, `remove-all` (whole platform removed), `migrate` (copy identical, old file untouched, overwrite refused, rollback clean, changed id refused, card unchanged). The card was then compared with the pre-run snapshot: identical once the five catalog caches (deleted by the install on purpose) were restored from the verified backup; no `._` stubs left; ejected. Finding: without a manifest, keep-media leaves the old-layout `tau.rom`/`tau-cold.bin`/`tau-loading.bin` in `common/` (they are only removed when a known release's layout says they are owned). Snapshots and backups: session scratchpad `e-proof/`.

## 2026-10-10: Omega against the real v0.6.0-preview.1 release

`crates/tau-core/tests/real_release.rs` (gated by `TAU_REAL_RELEASE_DIR`, installs only into throwaway folders): the real manifest parses (schema 2, clean tree, real `bitstream_features` HALCYON/LPC/POLY/SDRAM_BUSY against the ROM's `TAUFWNEED`, `rom_version` present, `replaces` empty), both real zips verify against `SHA256SUMS.txt` and the manifest, install into a scratch card with every post-install check passing (pairing Verified, release layout matches, identified by hash as the release), `check_card` clean, media platform of a Preview core is `tau` with build platform `tau_preview`, and the update check offers each Preview core exactly its own zip. Found and fixed: a Stable core with no carrying release was told "update available" with no download; it now gets "No published release carries ... yet" and the Preview release only as information (`others`). Persist names come out of the real registry (id 16 "Halcyon EQ preset"). Still unverified: `replaces` (the real release has none).
