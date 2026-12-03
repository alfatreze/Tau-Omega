# Where a library file goes on a card, before the single resolver (D-035)

`{p}` = platform id, `{f}` = file name. "Override" = a folder typed or chosen by the user wins.

| Place in the code | Analogue Pocket | Game Bub | DSpico | No platform | Override |
|---|---|---|---|---|---|
| `tau-engine` `default_dest_rel_for_target` (hardware `game_bub`) | `Assets/{p}/common/{f}` | `roms/{p}/{f}` | `roms/{p}/{f}`; nds or common: `roms/nds/{f}` | `common` | no |
| `LibraryPlatformDetail.svelte` `defaultDestForBinding` | same as engine | `roms/{p}/{f}` | same as engine | `common` | no |
| `LibrarySendModal.svelte` `defaultDestRel` (`{p}` from the chosen core first) | same | core chosen: `ROMs/{f}`; else `roms/{p}/{f}` | same | `common` | yes |
| `LibraryPullModal.svelte` `destRelFor` | same | `ROMs/{f}` | same | `common` | yes |
| `src-tauri/src/bit_cmds.rs` (target `gamebub`; `{p}` normalised) | `Assets/{p}/common/{f}` | `roms/{p}/{f}` | `Games/{f}` | `other` | no |
| `tau-targets` `resolve_rom_destination` (folder only) | the core's data slot, else `Assets/{p}/common` (unknown platform: nothing) | the core's own folder, else `roms/{p}`, user chooses | none | n/a | n/a |

Rows 1, 5 and 6 are covered by Rust tests; rows 2-4 live inside components and are recorded here from the source.

# Platform id spellings that disagree

| Registry (`tau-engine`) | Interface catalogue (`platformCatalog.ts`) | `vault_cmds.rs` / `mod_detect.rs` |
|---|---|---|
| `psx` | `ps1` (alias `psx`) | `ps1` |
| `virtualboy` | `vb` | |
| `2600` | `a2600` | |
| `ng` | `neogeo` | |
| `megacd` | `segacd` | `megacd` |
| `wonderswan` | see `gameVariants.ts` (`ws`, `wsc`) | |
