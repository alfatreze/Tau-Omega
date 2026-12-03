# Draft note to SpectrumDeck (not sent)

This is a draft for the owner to read. Nothing has been sent or written into the SpectrumDeck project.
Read against SpectrumDeck commit `f8d6afa`. The differences listed below come from reading source and documents and
have not been reproduced on a Pocket.

## What Tau Omega does

Omega writes the layout the core reads today: `index.bin` (version 1.1) and `artwork.bin` (version 1.1) in
`Assets/spectrumdeck/alfatreze.SpectrumDeck/`, and media under `Assets/spectrumdeck/common/Games/`. It merges with
what the card already has, keeps existing game IDs, paths and cover places, and never writes `controls.sav`,
`boot.rom` or the fonts.

On 2026-12-03 a library written this way (five TZX tapes added to nine games already on the card) was tried on a
Pocket and worked; the earlier saved controls were unchanged. Converted files have not been tried.

## Differences we found

1. **Two layouts.** The desktop companion and the Pocket Sync plugin publish to
   `Assets/spectrumdeck/common/library/` with generations. `docs/specs/POCKET_SYNC_INTEGRATION.md` calls this a
   staging place that the core is not claimed to read. A card filled that way shows nothing new in the core.
2. **Index version.** `integrations/pocketsync/src/library.rs` accepts only index minor version 0.
   `tools/catalog.py` compiles minor version 1 by default.
3. **Path length.** The catalog tools and reader allow paths of 255 bytes. `fw_open_release_slot` in
   `src/firmware/main.c` puts `/Assets/spectrumdeck/common/` in front and holds 255 bytes in all, which leaves 227.
4. **Tape player.** `src/fpga/core/tzxplayer.vhd` does nothing for blocks `18`, `19`, `23`, `26`, `27`, `28` and
   `2B`, and does not read past their contents, so it would take the contents for the next block. Empty text and
   group blocks look likely to do the same. Omega rewrites such tapes before sending them.
5. **Formats from the library.** Only TAP, TZX, Z80 and SNA start from the library. Omega copies disk images but
   leaves them out of the index.
6. **Covers.** The importers make no `artwork.bin`.
7. **Two path forms.** Indexes made by `tools/` name media as `common/games/...`; the core also accepts a path from
   inside `common/`. Omega reads both as `fw_open_release_slot` does.

## What would help

- A small machine-readable description of the layout the core reads: folders, file names, index and artwork
  versions, path limit and launchable formats. Omega would check against it instead of copying these facts.
- A written rule for game IDs (what they are derived from, and that they never change, since saved controls use them).
- A written rule for when the core's caches must be cleared after the library changes.
