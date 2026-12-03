# Core matching cases

`match-cases.json` is hand-written. It records which plugin a core belongs to, as the app behaved before the plugin manifest (D-033). The Rust matcher
(`tau-modules`) and the UI matcher are both tested against it, so the two cannot drift apart. `core` is a core read from a card; `context` is a lookup by id
and platforms only (no core loaded). `expect` lists the matching plugin ids on an Analogue Pocket.

`platforms.txt` is the registry's ids and extensions and `destinations.md` the destination rules, both as they stood before D-035.
