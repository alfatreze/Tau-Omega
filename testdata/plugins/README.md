# Core matching cases

`match-cases.json` is hand-written. It records which plugin a core belongs to, as the app behaved before the plugin manifest (D-033). The Rust matcher
(`tau-modules`) and the UI matcher are both tested against it, so the two cannot drift apart. `core` is a core read from a card; `context` is a lookup by id
and platforms only (no core loaded). `expect` lists the matching plugin ids on an Analogue Pocket.

`platforms.txt` is the registry's ids and extensions.

`destination-cases.json` is the current rule for where a library file goes (`tau-engine::layout`), tested by Rust and by the interface's copy. Changed on purpose from the earlier copies: a file whose system is unknown is no longer sent to `Assets/common/common`; Game Bub always gets `roms/{system}/` (two screens used `ROMs/`); Bit no longer uses `Games/` on DSpico; older ids such as `ps1` are filed under the registry's spelling.
