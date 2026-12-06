# SpectrumDeck Interop Notes (`sd-catalog-contract.v1.json`)

Status: **Aligned with SpectrumDeck commit `21108d4`** (`contractVersion: 1.0.0`, verified core `0.5.0-m4` at `f8d6afa`).

The vendored runtime contract sits alongside this note at
[`sd-catalog-contract.v1.json`](sd-catalog-contract.v1.json), and [`crates/tau-spectrum/tests/contract.rs`](../../crates/tau-spectrum/tests/contract.rs) verifies Tau Omega's encoders, path checks, `game_id` derivation, launchable formats, and TZX block normalization directly against it.

## Contract Resolution Summary

1. **Live SD layout formalized (`Assets/spectrumdeck/alfatreze.SpectrumDeck/` + `common/Games/`):**
   - Omega writes `index.bin` (`SDEKIDX1` v1.1 with `NAV1` trailer) and optional `artwork.bin` (`SDEKART1` v1.1) into `Assets/spectrumdeck/alfatreze.SpectrumDeck/` and media under `Assets/spectrumdeck/common/Games/`.
   - Legacy `Assets/spectrumdeck/common/library/` staging directory is officially deprecated (`readByCore: false`).
   - Protected files (`controls.sav`, `boot.rom`, `tamzen-*.bin`) are never written or overwritten.

2. **Media path bounds (`227` / `234` bytes):**
   - Stored `common`-relative paths (`Games/...`) are capped at `227` ASCII/CP437 bytes (`catalog::MAX_DEVICE_PATH`).
   - Legacy `common/`- or `alfatreze.SpectrumDeck/`-prefixed paths preserved from existing cards are accepted up to `234` bytes (`catalog::MAX_LEGACY_PREFIXED_PATH`).

3. **`game_id` immutability & UUIDv5 namespace (`7f3b9a20-4c18-5d42-9c10-500000000001`):**
   - Existing 16-byte `game_id`s in `index.bin` are always preserved across merges, title updates, path moves, and cover edits so `controls.sav` (`SDEKSAV1`) bindings stay intact.
   - New games derive deterministic UUIDv5 IDs under SpectrumDeck's published namespace `7f3b9a20-4c18-5d42-9c10-500000000001` (`ids::NAMESPACE`).

4. **Zero SD cache clearing on library sync:**
   - SpectrumDeck keeps no persistent catalog/cover cache on the SD card (only a 3-slot volatile FPGA SRAM cover cache cleared automatically on core reload).
   - Pocket OS menu caches (`System/*_cache.bin`, `*_viewby_*.bin`) are cleared only when `Cores/` or `Platforms/` metadata changes, never on library syncs.

5. **Known `tzxplayer.vhd` tape caveats (`docs/issues/006`):**
   - `tzx-flatten` in `crates/tau-spectrum/src/convert/flatten.rs` rewrites/strips all tracked unhandled desync blocks (`0x18`, `0x19`, `0x23`, `0x26`, `0x28`, `0x2B`), `0x27`, and zero-length underflow blocks (`0x13`, `0x21`, `0x30`, `0x31`, `0x32`, `0x33`, `0x35`) before sending TZX tapes to the card.
