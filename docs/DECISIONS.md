# Decisions

## D-001 — portable engine boundary

The Rust workspace keeps card inspection, scan, tag parsing, index encoding and verification in `tau-core`. The Tauri layer only exposes read-only commands and the Svelte UI only renders their results. This preserves the selected frontend-independent architecture.

## D-002 — safety boundary for T0/T1

No card-writing engine is present. The only CLI writes are an explicitly named local index or synth output, both requiring `--yes`; sync, move, delete and install remain unavailable until their plan/confirmation model exists.

## D-003 — initial visual language

Start with one high-contrast mint action accent and an intentionally sparse Cards screen. Pocket-edition accent choices are deferred until each pair is contrast-tested.

## D-004 — T2 confirmation and recovery

The sync plan is pure and deterministic. Execution requires its exact token; the CLI additionally requires `--yes` and a host-side manifest location. CLI mirroring requires a second matching token and an external verified backup. Baseline JPEG cover embedding is an explicit plan feature whose cover hash is included in the confirmation token; conversion/optimisation, cancellation and filesystem journaling remain unavailable rather than being implemented with weaker safety guarantees.

## D-005 — copy-only cover helper

The portable engine can discover folder covers and embed a baseline JPEG into MP3 or FLAC copies, preserving source bytes. Existing MP3 non-art ID3 frames and FLAC audio/other metadata survive the rewrite. The reviewed sync plan includes the cover hash, so an artwork change expires the plan. PNG, progressive-JPEG conversion and image optimisation are deliberately unavailable: progressive inputs are rejected before a destination copy is written.

## D-006 — host-side sync journal

Every confirmed sync writes a durable JSON job report to the user-selected host path before media copying begins, then replaces it with `completed` or `failed` state. The journal is refused inside the card media root, so it remains available after a card is removed. Mirror jobs use the same lifecycle report while retaining their independent deletion confirmation and backup requirements.

## D-007 — comparison precedes multi-core mutation

The T3 foundation is a portable, read-only media-root comparator. It classifies each supported file by relative path and SHA-256 as identical, left-only, right-only or different. No index or card file is changed. Future copy and move plans will consume this comparison instead of inventing their own duplicate logic.

## D-008 — whole-library core copy before move

The first T3 mutation is a complete media-root copy. It preserves relative paths, verifies each destination file, rebuilds only the destination index with its own root prefix, creates a host-side journal, and never deletes from the source. The portable/CLI move path adds two matching confirmation tokens, an external verified backup, and a source-index rebuild after deletion; it is intentionally withheld from the desktop screen until its explicit deletion review UI is completed. Selection and cleanup remain unavailable.

## D-009 — the portability target is Pocket Sync, and the boundary is a Rust crate

`tau-core` is kept reusable so it can be adopted by **Pocket Sync** (Tauri + Rust + TypeScript, the
established third-party Analogue Pocket manager). Because that host is Rust, the integration boundary
is an ordinary **crate dependency** — not a plugin ABI, not a C ABI, not WASM, not a sidecar process.
Neither Pocket Sync nor any comparable manager exposes a plugin system, so the realistic path is an
upstream contribution or a fork. The engine is therefore designed to be **easy to vendor** — a clean
API and no host assumptions — rather than to be a loadable artefact.

A second candidate host, Feishin (Electron, GPL-3.0, a Navidrome/Jellyfin/Subsonic streaming client),
was assessed on 2026-09-22 and **dropped**: no local files to index, no plugin API, no Rust runtime,
and little audience overlap. Non-Rust hosts, and any abstraction over remote media sources, are out
of scope until a concrete second host exists. The `tau` CLI's JSON output stays the fallback surface
for a non-Rust consumer, but nothing is designed around that today.

## D-010 — licence boundary with integration targets

Tau Omega stays **MIT OR Apache-2.0**. Pocket Sync is **AGPL-3.0**. Permissive flows one way: our code
may be incorporated into theirs, and the combined work is theirs to distribute under AGPL. **Code,
snippets and structure must never be copied from an AGPL or GPL project back into this repository** —
that would relicense Tau Omega by contamination. This is the same constraint tau-alpha already lives
under with GPL RTL. Integration work is exactly when this gets crossed by accident, so it is recorded
here rather than assumed.

## D-011 — boundary correctness before more features

The 2026-09-22 portability audit (`PORTABILITY_AUDIT.md`) found the engine internals sound and the
gaps all at the boundary: domain rules duplicated in both front-ends, English prose used as the API,
and no progress or cancellation. Those three are prerequisites for any host adoption and get fixed
before new feature work, ahead of the feature order in `STATUS_HANDOFF.md`.

## D-012 — assessed candidate hosts, and why player features come to us instead

Register of hosts considered, so none is re-litigated. Neither rejection was technical.

| Candidate | Stack | Verdict |
|---|---|---|
| **Pocket Sync** | Tauri 2 + Rust + TS, AGPL-3.0 | **Target** (D-009). Same device, same users, real adoption. |
| **Feishin** | Electron + React, GPL-3.0 | Dropped 2026-09-22: streams from Navidrome/Jellyfin/Subsonic, so no local files to index; no Rust; no plugin API; little audience overlap. |
| **awesome-music-player** (S1avv) | Tauri 2 + Rust + React, `lofty`, MIT | Assessed 2026-09-22, **not adopted as a host** — but kept as a reference, below. |

`awesome-music-player` is the **best technical fit of the three** — our own stack, offline-first local
files (MP3/WAV/FLAC/M4A/OGG), and a tag pipeline of the same shape — yet the weakest project: 28
stars, 22 commits, three releases in a four-day burst (6-9 June 2026) and quiet since. It has no
plugin API and none on its roadmap, whose third-party plans are Last.fm, a remote-control protocol
and a proprietary cloud backend. So adoption would mean an upstream PR or a fork, into a project with
unproven maintenance and effectively no audience.

**The structural reason none of these worked as a host**, worth keeping because it applies to the
whole "plugin in a media player" idea and not to any one candidate: a Pocket SD-card sync feature is
niche for a *general-purpose* player's users, almost none of whom own an Analogue Pocket. The benefit
accrues to our users, not theirs, so the upstream case is weak on merit no matter how easy the
integration is. Pocket Sync is the exception precisely because its users are Pocket owners.

**The useful direction is inbound.** `awesome-music-player` is MIT, which makes it the one candidate
we may legally borrow *from* — the reverse of the AGPL/GPL projects in D-010. Tau Omega's own SPEC
already wants an in-app preview player (extensions list, item 16), and that is where this gets used:
as a reference implementation for adding player features here, rather than as a host to plug into.

**If code is actually copied, MIT still requires attribution** — carry the upstream copyright notice
and licence text. D-010 says never copy *from* copyleft; this is the complement: copying from a
permissive project is allowed *with* its notice preserved, not silently.

## D-013 — release artifact versioning and layout

Every distributable app build is versioned with semver (`MAJOR.MINOR.PATCH`), kept in sync across
`Cargo.toml` (workspace), `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json`, and `ui/package.json`
— already the existing practice (v0.2.0 today; matches the `v0.1.0`/`v0.2.0` git tags already pushed).

Every release's build artifacts (platform bundles, checksums, release notes) are stored under a
root-level `releases/` folder, one subfolder per release, named `v{version}` to match the git tag
convention:

```
releases/
  v0.2.0/
    Tau Omega_0.2.0_aarch64.dmg
    Tau Omega_0.2.0_x64.msi
    Tau Omega_0.2.0_amd64.deb
    SHA256SUMS.txt
    RELEASE_NOTES.md
  v0.3.0/
    ...
```

Before committing a new release folder's contents, show a directory-tree preview for approval first
— release artifacts are typically binary and can be large, so review before commit rather than after.

## D-014 — test builds are `<next release>-alpha.<n>` under `releases/dev-builds/`

Builds that are not releases are filed in `releases/dev-builds/<target>-alpha.<n>/`, where `<target>` is the
next release's version (kept in `releases/dev-builds/TARGET`) and `<n>` counts up from 1 per target.
Semver pre-release identifiers sort before the release (`0.4.0-alpha.2 < 0.4.0`), so a test build can never be
mistaken for it, and `alpha`/`beta`/`rc` can be used as a goal gets close. It matches the Tau Alpha core's own
`0.6.0-alpha.N` convention. Binaries are not committed; each build's `BUILD.txt` (commit, date, SHA-256) and
`SHA256SUMS.txt` are. `tools/dev-build.sh` does the numbering. Releases still follow D-013 (`releases/v<version>/`).

## D-015 — Tau Omega work stays in the Tau Omega repo; integrate only what is on Tau Alpha `main` (2026-10-08, owner)
Omega roadmaps, specs and code are written and committed in this repository only; the Tau Alpha repository is read-only from here. A Tau Alpha feature becomes an Omega work item only once it is on Tau Alpha `main`
(release-bound), so Omega never tracks a moving branch (loadable meter packs, RAM-diet switches, 720p output wait). Branches and worktrees are kept few: one worktree for the line of work, merged to `main` and archived as tags
(`archive/...` on origin) rather than left as long-lived branches.

## D-016 — core marketplace and updater: catalog is a hint, the zip is the truth, nothing installs by itself (2026-10-15, owner)
Omega lists every core in the openFPGA Library (the public static API: no checksum, size, description or art in it) and installs one only through the existing reviewed plan, backup and rollback path. The catalog is API v3 (`api/v3/cores.json` + `platforms.json`): it lists every release with its direct download address and the core's own compatibility facts, so no GitHub lookup is needed to find or vet a download (only an optional best-effort checksum lookup for release assets, at download time; no token). Accepted addresses are exactly the two shapes the library uses: a GitHub release asset or a zip pinned to a full commit on `raw.githubusercontent.com`; the catalog's repository field may be stale and is not used to judge an address. Rules (full text `docs/MARKETPLACE_SPEC.md`): the zip is vetted before anything is decompressed (paths, symlinks, case collisions, size and entry limits, zip bombs, one core folder that matches the catalog id and its `core.json`); GitHub's per-asset digest is verified when published and a release with no checksum is allowed with a visible notice; only the openFPGA Library, `api.github.com` and `github.com` are contacted; a licence file is never downloaded (the user supplies it); updating replaces `Cores/<id>` files only and keeps the user's ROMs, saves, settings and licence file. The automatic check follows the existing update setting; installing and "Update all" are never automatic (one reviewed plan per core). Community cores have no Tau firmware pair: their verdict is the version alone (`PairStatus::NotApplicable`), versions that cannot be ordered are never guessed, and a slot without an `id` or a user-supplied required file is a warning, not a failure (proven on the real Arduboy core). Tau's own cores stay on the Tau update path; a shared approach is later. Core art (36x36 icon, 521x165 platform banner) comes from the library site's own pre-rendered PNGs, fetched lazily for what is shown, cached for a week and revalidated with the ETag.

## D-017 — Tau Omega becomes a manager for the whole device, not a Pocket Sync dependency (2026-10-16, owner)
The project no longer aims to be adopted by Pocket Sync as a crate (this supersedes D-009's portability target; D-010's one-way licence boundary still stands). Reasons (owner): the two projects began to overlap heavily; Pocket Sync was not as flexible as the goals need; and the owner does not want to put AI-written code into someone else's project, nor to try to share compact features without the know-how to do it properly. Tau Omega is to become a complete manager for Analogue devices, starting with the Pocket: media libraries and ROM sets, saves, screenshots, cores, firmware and settings, plus integrations with community services. It stays extensible and developer friendly (portable engine, CLI and JSON surface, documented formats; extension APIs to be defined). All earlier support is kept and expanded. The codebase is being reorganised to separate Tau-specific parts from general ones; the order of that work is `ROADMAP.md`.

## D-018 — the interop mailbox with Tau Alpha (2026-10-26)
Messages with Tau Alpha travel as numbered files in one outbox per project (`docs/interop/to-alpha/` here, `to-omega/` and the ledger in Tau Alpha's repository), answered by id, with fixtures referenced by path and SHA-256 instead of pasted or copied. Real captures stay in `testdata/` with a provenance README; Tau's `rehearsal-*` packages are read in place. Details: `docs/interop/README.md`. The two held decisions about the Waterfall wasm twin and a pinned lab drop (D-007 in the ledger) are still open and need the owner.

## D-019 — pinned Tau Alpha meter lab drops are an approved exception to "never share literal files" (2026-10-26, owner)
Approved on Tau Alpha's request (interop D-007): a verbatim, never-edited copy of a drop made by Tau Alpha's `tools/make_lab_drop.py` (with its `MANIFEST.json` and `SHA256SUMS.txt`, the Tau Alpha commit recorded) lives in `vendor/tau-lab/`, including the committed WebAssembly module of the SOUND MAP twin. Drops are added only with `tools/pin-tau-lab.sh`, which verifies them and refuses to overwrite. The Meter Lab shows the lab's built page in a sandboxed frame. Nothing else from Tau Alpha is copied; real captures in `testdata/` keep their own provenance READMEs.


## D-020 — a Video section for Tau V (TNV3), planned before Tau V reaches `main` (2026-10-30, owner)
Omega gets a Video section modelled on the music sync: scan, plan, transcode on the computer to Tau V's own format (TNV3 container, TVC video, TAC audio), copy to the card and verify. This is an explicit exception to the ROADMAP rule that a sibling feature is planned only once it is on that project's `main`: Tau V's TNV3 work lives on an unpushed worktree branch and no player runs on a Pocket yet. Gate: nothing is written to a card as `.tnv3` until Tau V has a player release that opens it, and every Omega piece is checked against Tau V's own vectors. Tau V's repository is read-only and shares no files with Omega (D-010). Plan: `docs/VIDEO_SYNC_PLAN.md`.

## D-021 — Omega's Video section and the standalone Tau Encoder / CLI are two front ends to the same encoder (2026-11-05, owner)
No overlap to resolve: Omega is the full experience (scan, plan, encode, card sync, library); Tau Encoder (app) and the `tau-video` CLI are for people who want only the encoder. Omega drives the CLI as a sidecar (`docs/VIDEO_SYNC_PLAN.md` V-A, `docs/TAU_VIDEO_CRATE_REQUIREMENTS.md` section 0) and does not fork or reimplement the encoder, so a fix to the encoder reaches both. Consequence: the CLI's JSON contract is a public interface that both front ends depend on.

## D-022 — "hidden" is Omega's own state: a hidden preset is not on the Pocket (2026-11-07, owner)
The Pocket has no hidden presets (its firmware reads only each index entry's id and name, and the owner saw a preset written with the index's hidden bit still listed). So in Omega a hidden preset is **removed from the card and kept in Omega's own library** (per card, per meter) with its id reserved; showing it again puts the same preset back under the same id. Omega never writes the index's hidden bit. Deleting a preset (not hiding it) retires its id for good. A card whose index has the bit set (the first real-card test wrote it) reads as visible. Supersedes the "hidden flag" wording in the plan and in interop message 007 (F-032 is withdrawn: no firmware change is wanted).

## D-023 — Tau Alpha's Pocket Sync plugin may use `tau-core` as its engine, by git tag (2026-11-11, owner)
Tau Alpha has started a Pocket Sync plugin for TAU in its own public MIT repository (WebAssembly, run by Pocket Sync with Extism). It rebuilds a card's library from the card and writes the name and cover sidecars, which is what `tau-core` already does (scan and tags, `build_index_with_names`, `name_sidecar`, the cover encoder). The owner decided that the plugin uses `tau-core` itself, so the plugin and Omega share **one** index builder and cannot drift apart, instead of keeping a trimmed copy that follows every format change by hand (Tau Alpha message 015, A015/R-1).
**How it fits what is already decided.** D-017 stands: Omega is not adopted by Pocket Sync, and none of Omega's code is put into Pocket Sync's own project; the plugin is a separate repository that the host loads at run time. D-010 stands and stays one-way: our code may flow into an AGPL host (our licence is MIT OR Apache-2.0, the plugin's is MIT); nothing of theirs is copied back. D-001 is served: the engine stays UI-free and portable, and now also builds for WebAssembly. The ROADMAP rule that the two repositories never share literal files is kept in letter (nothing is copied; Tau Alpha depends on a tagged commit of Omega, read-only) and this is recorded as an exception in spirit, like D-019.
**Terms.** (1) The tags are named `tau-core-wasm-N`, never `v*` (a `v*` tag starts Omega's release build). (2) A tag promises that commit only: `tau-core`'s API is not frozen and may change in any later commit; a change that breaks the plugin is allowed, the plugin pins its tag and moves when it chooses. (3) Omega's CI keeps `tau-core` building on its own, with and without the `serde` feature, on a computer and for `wasm32-wasip1` (job `engine`). (4) On WebAssembly the disk-space questions answer "unsupported" (`storage::total_space`, `available_space`, `allocation_granularity`): callers other than `volume_space` already treat a failed measurement as "cannot measure, do not block", so `volume_space`, `card_breakdown`, `diagnostics` and the capacity check of an install plan are not for plugin use. (5) `serde` became a plain dependency of `tau-core` (its derive macros stay behind the `serde` feature): the engine did not build on its own before, because `name_sidecar` used `serde` while it was optional. (6) "Builds for WebAssembly" is not "works on WebAssembly" (Tau Alpha 016: the scan used threads, which WebAssembly lacks): Omega's CI runs the tests written for it (`scan::reader_tests`) in Node's WASI host (`tools/run-wasi-tests.mjs`), and the scan reads with one reader when it has only one thread. (7) Some engine code still panics on WebAssembly because it asks for a process id or the temporary folder (`std::process::id()`, `std::env::temp_dir()`): temporary file names in `sync`, `journal` and `core_add`, which are not for plugin use; the plugin's functions are `scan_dir`, `card_name::reachable`, `build_index_with_names`, `parse`, `verify` and `name_sidecar::write_sidecar` (the ones to keep stable, A016/1).

## D-024 — If Omega verifies signed meter lists, it uses `ring` for ed25519 (2026-11-12, owner)
Tau Alpha's external-meters design (branch `external-meters`, not decided by its owner) has an optional "verified" tier: a signed `index.json` (ed25519, a public key built into Omega). The choice of signature code was open; the owner chose **`ring`**: it is already in Omega's build through the HTTPS update check (`ureq`), so it adds no new crates, only a direct entry in our own `Cargo.toml`. This is a decision about the library only: nothing is built, the dependency is **not added yet**, and it is added (with its real cost in `docs/DEPENDENCIES.md`) only when the signature work starts, which needs Tau Alpha to keep the branch. `ed25519-dalek` is the fallback if `ring` ever stops fitting. Where it would be used: `tau-net` or `src-tauri` (the crates that already carry the HTTPS code), never `tau-core` (D-001, and `tau-core` must keep building for WebAssembly).

## D-025 — Feedback reaches GitHub through an owner-run Cloudflare Worker; Omega carries no token (2026-11-14, owner)
Users can send categorised feedback (with a few pictures or files) from the app; it becomes a public issue on `alfatreze/Tau-Omega`. Options weighed: a prefilled GitHub page (no secret, but no categories as labels and no attachments from the app), GitHub sign-in inside Omega (the API cannot take attachments) and a relay. **The owner chose the relay: a Cloudflare Worker like the one already run for another project.** Terms: (1) Omega never holds a GitHub token; the Worker holds one limited to Issues on that repository. (2) The app sends fields only; the Worker writes labels and text. (3) Everything is public and the page says so before Send. (4) Attachment limits are 4 files, 5 MB each, 12 MB in all, checked by type and bytes on both sides. (5) The sender side is built first and cannot send until the service exists. Scope and open questions: `docs/FEEDBACK_SERVICE.md`.

## D-026 — Multi-device support starts with Game Bub (2026-11-26, owner)
Tau Omega expands beyond Analogue Pocket to a multi-device architecture via `DeviceKind` (`AnaloguePocket`, `GameBub`). Game Bub's core directory (`https://cores.gamebub.net/cores.json`, `schema_version: 1`) is added as a marketplace catalog source, browseable even without a card open via a device switcher and auto-selected when a Game Bub card is opened. Card detection inspects `core.json` structure (never folder casing alone, since macOS/Windows are case-insensitive). First pass covers G0–G3 (device detection, read-only card/core/BIOS inspection, Game Bub Marketplace & update verdicts, and safe zip vetting/install/update/remove supporting both `cores/<id>` and `<id>` layouts plus multi-core zips). Because no physical Game Bub unit is on hand, Game Bub support is labelled community-tested beta and paired with `docs/GAMEBUB_TEST_CHECKLIST.md`; G4 helpers (`/system/` BIOS installer, GBA `.json` overrides) wait for community feedback. Spec: `docs/MULTIDEVICE_GAMEBUB_SPEC.md`.

## D-027 — Architecture v3 multi-system modular spine (2026-12-01, owner)
Formalizes evolving Tau Omega into a clean **MIT OR Apache-2.0** multi-system architecture (`Tau Omega / Architecture v3` Figma page), replacing the abandoned PocketSyncNEO rebuild while adopting its strongest safety patterns conceptually: explicit Durability Evidence Ladder (`Planned → Staged → Committed → Flushed → Verified → Safe to Eject` + `Needs Recovery`), typed `BoundArtifact` move-with-dependents (`re-key`, `rebuild`, or `refuse`), Offline Intent vs. Observed Inventory, capability-scoped source adapters, 4-level policy inheritance (`Global → Platform → Core → Item`), and `ApprovedTempRoot`-style staging isolation. Strict one-way licence boundary (`D-010`) remains non-negotiable; `W1` is the sole device writer with zero legacy `W2`/`W3` writers and zero `G0–G6` waterfall gates. **`M1 (v0.7)`** focuses strictly on the modular workspace spine (`tau-engine` [WASM-safe per `D-023`] / `tau-targets` / `tau-modules` / `tau-providers` under `tau-host`), unified Host SQLite + OS Keychain state, generated typed IPC, and unified Activity / Durability UI. New crate dependencies (SQLite, OS Keychain, Rust→TS IPC type generation) require explicit owner approval per `CLAUDE.md` before addition.

## D-028 — Core plugin tab registry as standard extension UX (2026-12-01, owner)
Core-specific modules (`Music`, `Playlists`, `Meter Lab`, `Halcyon EQ`, `Appearance`, and future system specialists) render declaratively as capability-gated tabs inside Core Details via `ui/src/lib/coreExtensions.ts`, ordered ahead of generic `Files` instead of appearing in the top-level sidebar menu (whose accordions default closed). Backend Rust modules and Tier-D descriptors publish typed capability manifests across IPC and submit all mutations solely through the single W1 Review Gate and Activity queue.

## D-029 — Composable Hardware + Software Stack packs, user-curated systems, and Card Setup Wizard (2026-12-01, owner)
Following Analogue Pocket and Game Bub (`D-026`), Tau Omega replaces a closed `DeviceKind` enum with an open `TargetId` + `TargetRegistry` and two-layer composable **Tier-D packs** (pure declarative data, zero arbitrary executable code):
- **Default & user-curated systems:** **Analogue Pocket** is the sole built-in system enabled by default; **Game Bub** (existing Tier-N driver) and all additional hardware/stack packs are user-selectable/downloadable modules so users fully define which systems appear in Tau Omega.
- **Hardware Pack (`hardware.json`):** Physical device identity, hardware **revisions** with visual ID cues and brick-safety guards (e.g. `M3i Zero` vs `GMP-Z003`, `EZ-Flash Omega DE` Rev A vs B), one or more **transports** (`sd_library`, `uf2_bootloader`, `cart_virtual_msc`, `native_protocol`), onboard firmware update method (`uf2` drop, SD root file, USB serial), pre-sync safety warnings (volatile SRAM/FRAM save-flush checklists), compatible Software Stacks, and per-stack boot shim overrides.
- **Software Stack Pack (`stack.json`):** Reusable OS/kernel/loader descriptor (`pico-loader`, `twilight-menu`, `ysmenu`, `m3-sakura`, `onion-os`, `muos`, etc.) defining SD layout & discovery probes (`nds-bootstrap.ini`, user ROM roots, parenthesized tags), save adapter rules (extension, padding/trimming), boxart conversion specs, cheat DB path, BYO local BIOS/co-processor hash manifests (never downloading copyrighted blobs), and transactional provisioning ops (`fetch_artifact`, `extract`, `copy_rename`, `mkdir`, `delete`, `dldi_patch`) executed through `ApprovedTempRoot` and the single W1 Review Gate.
- **UI Topologies:** `MultiCoreHost` (Pocket, Game Bub, MiSTer), `SystemOrCart` (DSpico, M3, Luma3DS/TWiLight, EverDrive, EZ-Flash, handheld CFWs), and `CartLinker` (single-cart dump/flash/save-backup tools such as `GBxCart RW` / `Joey Jr`).
- **Security, offline resilience & WASI boundary:** Signed/SHA-256-verified Pack Index (HTTPS allowlists, Ed25519 via `ring` per `D-024` in host/net crates only), cached in Host SQLite so installed packs work offline; pure schemas and matchers stay in `tau-engine` (`wasm32-wasip1`-safe per `D-023`) and `tau-core` stops growing with per-target code.
- **Card Identification & Confirmation Wizard:** Every newly scanned SD card/volume runs ranked auto-detection. Unambiguous high-confidence existing cards (single `High` candidate with `revisions.len() <= 1` and resolved stack) silently auto-bind as `KeepExisting` in Host SQLite (`card_bindings`); blank, unrecognized, ambiguous, multi-revision, or missing-stack cards—or explicit **Change system** clicks—open the confirmation/definition wizard so the user chooses Hardware (+ revision), Software Stack, and initial layout.
- **Pilot & rollout order:** **`M3 · v0.9`** ships the open `TargetId` + `TargetRegistry`, `DescriptorTargetDriver`, User System Manager, Card Setup Wizard, and the first modular pilot pair (**`DSpico` Hardware Pack + `Pico Loader` Software Stack Pack**). Fast-follow packs (**Luma3DS**, **M3 DS Real / M3i Zero**, **TWiLight Menu++**, **YSMenu**, **EZ-Flash / EverDrive**, **MiSTer / handheld CFWs**) follow without core engine rewrites.

## D-030 — Self-contained local host vault + pluggable `LibrarySourceAdapter` (2026-12-01, owner)
Tau Omega functions offline out of the box as a **self-contained local host ROM and media vault** (`LocalVaultAdapter`, `M2 · v0.8`), while exposing a pluggable **`LibrarySourceAdapter`** abstraction (`tau-providers`) so users can optionally connect self-hosted **RomM** servers (`M3 · v0.9`) or future remote library backends (NAS, other self-hosted vaults) without tying core workflows to any single external server.

## D-031 — Analogue Pocket Dev Tools extracted into standalone MIT repo; per-system updaters & alerts modularized (2026-12-01, owner)
Analogue Pocket-specific core developer tooling and hardware diagnostics do not belong inside Tau Omega's everyday multi-system manager and are extracted into a separate cross-platform MIT repository (`https://github.com/alfatreze/analogue-pocket-dev-tools`, `apdt` CLI + Tauri desktop app):
- **Extracted out of Tau Omega:** Pocket core development loop (`Builds`, `Results`, `Check`, `Builder`, `.omega-role` Real/Test card role) and Pocket Diagnostics (`Send diagnostics` zip, `interact_persist` / QR / TPG decoders, removing the `rqrr` dependency from `tau-core`), alongside a copied monochrome `.bin` image converter (`icon.bin` 36×36, `platform.bin` 521×165) and a new openFPGA Package Editor Studio with live card preview and direct GitHub submission (`openfpga-library/analogue-pocket`).
- **Retained in Tau Omega:** Shared user-facing card media helpers (`list_screenshots`, `read_core_icon`, `read_platform_image`, `preview_art_sidecar`, `icon.rs`, `artwork.rs`) and `General -> Pocket Image Converter` stay in Tau Omega for everyday card customization and plugin/game art workflows.
- **Modular System Updaters & Alerts:** Global firmware update banners and per-device updaters are abstracted into `ui/src/lib/systemUpdaters.ts` + `ui/src/lib/SystemAlertsHost.svelte` + per-system modules in `FirmwarePanel.svelte` (`analogue_pocket`, `game_bub`, `dspico`), driven directly by installed/enabled packs in `packCatalogStore` and active card bindings.

## D-032 — Offline Intent queueing & auto-reconciliation on card reconnect (2026-12-01, owner)
While a previously bound SD card is disconnected (`card_bindings`), users can queue transfer, removal, or save-sync intents (`OfflineIntentRecord`) in Host SQLite (`offline_intents`, schema `v4`) from **Library** without touching any storage device. Whenever a bound SD card reconnects (`inspectAndMaybeWizard` -> `offline_intent_reconcile`), `tau_engine::reconcile_offline_intents` diffs queued intents for that canonical card against live card and host SHA-256 hashes (streamed with bounded reads, WASI-safe) and assigns deterministic verdicts (`ready`, `already_satisfied`, `drift_conflict`, `blocked_missing_source`). Any non-empty reconciliation plan surfaces an alert banner in `SystemAlertsHost.svelte` and opens `OfflineReconcileModal.svelte` for user review; `offline_intent_execute` requires the exact `plan_id` confirmation token, acquires the W1 `begin_card_write` lock, validates FAT32-safe card-relative paths, stages writes via `ApprovedTempRoot` + `sync_all`, creates outside-card SHA-256 backups before overwriting/deleting, auto-retires `already_satisfied` intents, leaves drift conflicts skipped unless explicitly included, and records an atomic `ActivityRecord`.


## D-033 — Core plugins are declared by one manifest and compiled in (2026-12-03, owner)
A plugin is described by a data-only manifest in `tau-engine` (id, match rules, activation, views, sections, capabilities, settings, platforms, card layout, formats, converters, publisher, providers; every part optional). `tau-modules` is the registry; the code behind a plugin ships inside Omega. Nothing is loaded at run time yet; a later run-time tier stays possible. The UI reads the manifests from a generated file (`ui/src/lib/generated/corePlugins.json`, checked current by a Rust test) and keeps only a map from view id to screen. A core's own conventions (Tau Alpha's release manifest, data slots, asset sections, meter packages) stay inside its plugin and do not shape the plugin structure. Supersedes the two unconnected lists of D-028 (`coreExtensions.ts` and the old module descriptors).

## D-034 — Plugins may add main-menu sections, placed by the user (2026-12-03, owner)
A **view** is one screen; a **section** is a named group of views. A section can show as tabs on the core page, as its own main-menu entry, or both (Settings -> Plugins). Default placement is the core page, so nothing moves until the user asks. A section may also be menu-only.

## D-035 — One platform registry and one destination resolver (2026-12-03, owner)
`tau-engine::platforms` is the only platform table; other ids are aliases. Where a file goes on a card is decided in one place in the engine. When several installed cores claim a platform, the user chooses.

## D-036 — Converters never touch originals; a converted file is another version of the same game (2026-12-03, owner)
Per input format a setting names the automatic target or "off". Output goes to an Omega-managed folder, is listed under the same game, becomes the preferred version for sync, and is marked untested when the conversion is lossy or guessed. Conversions are written from public format specifications; no GPL code.

## D-037 — Metadata providers are declared by plugins, run by the host (2026-12-03, owner)
A provider declares hosts, credentials, rate limit and attribution; only Omega's host code opens connections. Lookups that send file hashes are off until the user turns them on.

## D-038 — SpectrumDeck: write what the core reads today (2026-12-03, owner)
`index.bin` and `artwork.bin` go to the core's own asset folder, media to `Assets/spectrumdeck/common/`. `controls.sav`, `boot.rom` and the fonts are never written. A pinned byte copy of SpectrumDeck's synthetic MIT library fixtures (with source commit and hashes) is an approved exception like D-019. Disk images are accepted and copied but stay out of the library index until the core can launch them.

## D-039 — A plugin library is one manifest and one backend (2026-12-03, owner)
The app's commands and screens know no plugin by name. A plugin that keeps a library declares it in its manifest (card folders, platform, formats, converters, the files its core needs, whether Library sends go through it) and supplies a `LibraryBackend` (`tau-engine::backend`) that only turns bytes into bytes: game IDs, reading the card's library, merging, covers, pictures and conversions. The host alone reads and writes files, keeps backups and uses the network. Both are registered in one list in `tau-modules`. `src-tauri` may use a plugin's own crate in tests only, and a made-up second plugin in the tests must pass through the shared code unchanged. Replaces the by-name wiring of the first SpectrumDeck build.

## D-040 — One model answers "what is this file?" and "what can this core take?" (2026-12-03, owner)
Written in `docs/FILE_TYPES_AND_CAPABILITIES.md`. Three kinds of knowledge: systems (the platform table), plugins (manifests: extra file types, folder names, quirks of a core its files do not state) and cores (what their file slots load, learned from the user's cards). The user's own choices sit above all of them and are stored apart (`file_system_choices`), never inferred from an earlier scan. One resolver, `tau-engine::filetypes`, files every file (library scan, imports, patch results); nothing else decides it. Order: the user's choice, then contents for names that cannot settle it, then a folder named after a system, then an extension that only one system claims or has a usual owner; otherwise unknown. Containers and generic types never settle a system alone. Cores only speak for types nothing declares. Not-games stay out of the list; audio is listed only where a folder or choice puts it in a system. Library send warns (never blocks) when a core does not list a file's type. Music: which cores play music and which screens they get comes only from manifests matched against core facts; a fallback plugin covers any core that declares audio; the audio types Omega can put on a card are one list (`filetypes::PLAYABLE_AUDIO`); a core's documented limits live in its plugin's manifest. Tau's own index, sync and release rules stay Tau's (D-033).

## D-041 — Game databases: downloaded when asked, matched locally (2026-12-03, owner)
Omega can check library files against `libretro-database`'s copies of No-Intro and TOSEC (CC BY-SA 4.0; the original projects' own terms are not confirmed). Lists are never bundled or redistributed: they are downloaded only after the user turns the feature on (`DatabaseConsent`), sees which lists and roughly how large, and starts the check. Only the list's name is in a request; files are matched on this computer by size and CRC-32 (also past a copier or emulator header, and from a ZIP's table of contents). A match is evidence for the one resolver and outranks everything but the user's choice; a file listed under several systems it could be keeps its system, or stays unknown. A match lapses when the file changes. Redump is not used yet (raw disc tracks; compressed images would not match).

## D-042 — Taking in files is a reviewed, one-time import (2026-12-04, owner)
**Import…** (Files & Imports, drag and drop, first-time setup) looks at the chosen files and changes nothing. Every file lands in one group with a reason: certain and likely (ticked), needs you, disc sets, BIOS and boot files, already in your library, other files (all unticked). What happens to originals is asked each time: copy, move, or leave in place (the chosen folder becomes a library folder); a default can be saved and changed in Settings, Library. Nothing is written before a shown plan is confirmed (D-004), nothing in a library is replaced (a different file with a taken name gets a number), a move removes an original only after its copy is verified, disc sets are never split (link only until they are grouped), a folder that holds or sits inside a library folder cannot be linked, and files left out of a linked folder stay out until brought back. Each import is journalled and can be undone where files are unchanged (D-006). The same resolver files everything (D-040); a database check inside the review (D-041) is kept as a database match, not as the user's choice. A library scan also says how many files it did not list, and why.

## D-043 — Saves are copied to this computer with a date, and put back only by choice (2026-12-24)
A core's Saves page makes dated copies of its saves and save states on this computer (never on the card; making one only reads the card). A copy exists only once every file in it was read back; copying again with nothing changed adds none. Putting a copy back is a review first (D-004): each save is compared with the card by content, and dates are shown to help the user choose. A save that is newer on the card is never ticked for the user, and the button is not highlighted when anything would be replaced. What is replaced is first kept as a copy of its own, writes go beside the target and are checked before they take its place, and a restore that stops says how far it got. Saves go only where the core on *this* card reads them: its save folders on a Pocket card, beside its game on a Game Bub card. A copy from one card can go on another card with the same core; that review is how two cards are compared. The core's own settings file among the saves is neither copied nor written. **Not offered:** automatic syncing, and moving a save between different handhelds or cores, until real saves have been tried both ways (formats, clock data and padding differ). Replaces the save sync planned with D-029; its database table stays, unused (additive-only rule).

## D-044 — A disc and its tracks are one thing (2026-12-24)
A `.cue` or `.gdi` and the files it names count as one disc. Only the files that are there, in or below its own folder, belong to it; a cue sheet of MP3 or FLAC files is an album, not a disc. The library shows the disc and hides its tracks, never offers either as a duplicate (two discs often have the same text), and never moves or renames a track, or moves a disc, by itself, since the names and the folder are what hold it together. Sending, removing and dismissing a disc take its tracks along. The discs of one game are one title: "the best version" means every disc of it, and "one version per game" keeps one version of each disc. The sets are worked out by each scan and import and stored beside the scan's other results; nothing in the library table changes.

## D-045 — What was read from a file is kept while the file stays the same (2026-12-24, owner)
A scan keeps what it read from each library file (its header, the names inside a ZIP, its fingerprints, its checksum) in `file_facts`, with the file's size and date. While both are the same the file is not opened again; a date less than five seconds old is not trusted, and "Read every file again" ignores all of it. Only readings are kept: the system is decided afresh on every scan (D-040), so a new rule, core or choice applies at once. `file_facts::READER` goes up when a reader changes, which makes every file be read once more. Nothing in the table may decide that a file is replaced or removed (safety rule 14). The table is apart from `vault_items` because every scan, also Stable's, writes that one anew. A folder that had games and now shows none, or that had 20 or more and lost over half, changes nothing until the user says it is right: an unplugged drive can leave an empty folder behind. A file that is gone and a new one in the same library folder are the same file when their contents are (or, where the old contents were never taken, when name, size and date are) and nothing else could claim either; `carry_path` in the store then takes everything kept under the old path along, as it does for moves made in Omega.

## D-046 — A card is known by its volume (2026-12-24, owner)
A card's name is `ledger_host::card_key`: the volume's ID and size (Windows: the volume's serial number, from `vol`). Never where it is mounted, and never its label. The `cards` table keeps where each was last seen and what the user said it is for; a waiting change keeps the card it is meant for in `offline_intents.card_id`. The path-based rows Stable reads (`card_bindings`, `offline_intents.card_key`) are still written, and follow the card that is connected. A change goes only to its own card. Where Omega cannot tell (an entry from an older version, a card chosen while away when two share its path, a card that may have been formatted since) it asks "Is this the same card?" and sends nothing until answered. A volume with no ID gets a passing name that holds only while it stays connected and Omega runs, so its changes are asked about again next time. The verification ledger stays off on Windows until it has been tried there.

## D-047 — Reviewing may remember, replacing may not (2026-12-24, owner)
What a library file or a card file holds is remembered with its size and date (`file_facts`, and `card_files` for cards, by card), so putting files on the waiting list and reviewing it read only what changed (`known_files.rs`). That decides what to *propose*. A file about to be replaced or removed is read again first, and left alone when it is not the one reviewed; every copy is read back as before (safety rules 3 and 14). `card_files` also keeps what Omega put on a card and its fingerprint then, which is the only ground for ever offering to remove a file. Many changes are queued in one transaction, all or none; a new change for the same place on the same card takes the place of the waiting one, and two different files that would get one name are refused. Stop is heeded between two files.

## D-048 — Card profiles propose, the user disposes (2026-12-24, owner)
A profile is an ordered list of collections, systems and games, each with a choice of versions, and a list of games that never go to the card. One can serve several cards; a card (by volume, D-046) has one. The interface works out the files with the Library's own grouping and filters (`libraryGames.ts`, `cardProfile.ts`); `tau-engine::card_profile` compares them with the card and with what Omega sent; sending goes through the waiting list (D-047). Rules: nothing runs by itself; removals and files that differ on the card are never ticked; only files Omega sent, unchanged since, outside `Saves`, are offered for removal, and everything else is counted and left alone; a game that has no place now (no core, no system, drive away) does not make its file on the card "leave"; each change carries what the user saw on the card (`IntentRequest.card_sha256`), so a file that changed in between waits instead of being replaced; when it does not fit, entries from the end are suggested and nothing is cut. Music, plugin libraries and games patched while sending keep their own ways.

## D-049 — Favorites and play counts follow the music library (2026-12-25, owner)
TAU 0.9 keeps them in `Saves/<platform>/<core>/tau-user.bin`, by track number, bound to one build of `tau-library.tdb` (Tau Alpha message 038; their spec, section 11). Omega may therefore write that file, in one way only: moving it to the library that replaces the one it belongs to. `tau_core::user_state` is the pure part and `user_state::card` the card part; every path that replaces or removes the index goes through it. Before the first write, each such file on the card and the index it belongs to are copied to `<app data>/user-state` and read back; if that fails, nothing is written. After the swap each file is moved: only its older half is written, magic word last, and read back, so what the player saved last stays in the other half. A move that fails does not undo the library: the next run finishes it from the kept index, and Refresh library offers it by itself. A file Omega cannot place (another size, a newer version, an unknown library, no room) is left as it is and the user is told once. Which files belong to a library is decided by where the installed core reads its library, not by the folder's name. A package never replaces or removes a save or the library index, also when an install is undone. A dated copy of saves (D-043) keeps the index its `tau-user.bin` belongs to, and putting it back moves it to the library there now. Omega did not edit favorites or playlists at first; see D-050.

## D-050 — The user can edit favorites and playlists in Omega (2026-12-25, owner)
This widens D-049 (Tau Alpha messages 041 to 043; their spec, sections 6, 10 and 12). `user_state::edit` changes the bytes, `user_state::card::mine` works on the card, and the Favorites page of a TAU core is the only screen. One edit is one new generation in the older half of the file, after a copy of the file and its library on this computer, and it is read back. A file bound to an earlier library, or holding plays the player noted meanwhile, is moved first as its own generation. An edit says which state of the card it was made on and is refused when the card changed since. Refused with nothing written: a name the Pocket cannot show, more than 32 playlists or 300 tracks, a playlist section over 9,420 bytes, a newer version, a file that is not there (the Pocket makes it) or damaged (a copy can be put back). Play counts are shown, never edited. There is no review step for one click, because every edit can be undone by putting its copy back; that is the exception to D-004, and it covers this file only.

## D-051 — Omega writes the lyrics file beside the library (2026-12-25, owner)
`tau-lyrics.bin` is made from the .lrc and .txt files beside the songs and from the lyrics inside them, whenever Omega writes `tau-library.tdb` for a core that uses `tau-user.bin` (TAU 0.9). It is derived data: a failure to write it never undoes the library, and the user is told. A package never replaces it. A sync carries the lyrics file beside a song when the card has TAU 0.9. Refresh library offers to write it on a card that has none.

## D-052 — Presets go in the folder the installed player reads (2026-12-25)
Since TAU 0.7.5 the Pocket reads `tau-presets/<first eight digits of the meter's id>/`, and the files carry the low half of that id. Omega kept writing the older numbered folders, so its presets did not appear there. It now uses the newer folder when the card has it and the numbered one otherwise. Presets that an older Omega left in a numbered folder beside a newer one are left alone and are not shown.

## D-053 — The Marketplace shows ratings and player counts, and only reads them (2026-12-25, owner)
They come from the openFPGA cores API (`https://openfpga-cores.mattpannella.workers.dev`, MIT, github.com/mattpannella/openfpga-cores), which pupdate and Pocket Sync show too; the openFPGA Library's own API v3 has none. Two public GETs, `/ratings/scores` and `/usage/cores`, cached like the catalog. They are asked for after the list, on their own, so the Marketplace works the same when the service is slow or away. "Highest rated" draws each average towards the average of all votes with the weight of five votes, because most cores have one to three; the stars shown are the plain average. The figures are matched by core id and belong to Analogue Pocket cores only. Omega sends no rating (the service takes them from its website only) and never the Pocket's `recent.bin`, which names the games people play; sending it would need a new decision and the user's own yes.
