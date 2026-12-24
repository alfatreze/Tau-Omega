# Tau Omega 0.6.8

This update adds full support for **Tau Alpha v0.8.0** and refines cue-sheet and chapter syncing based on real-card testing.

## What's new

- **MP3 seek tables (`TSEK`) & MP3 cue tracks.** Variable-bitrate MP3s now get a compact seek table in the library index so scrubbing, chapters, and MP3 cue tracks land accurately on Tau Alpha v0.8.0. Untagged VBR MP3s also report their exact length instead of a first-frame estimate.
- **Tau Alpha v0.8.0 package compatibility.** Core zip vetting and installing now cleanly skip root `LICENSE`, `NOTICE.md`, and documentation files/folders shipped with Apache-2.0 releases without ever copying them to your card.
- **Plan-time cue warnings.** Warns before syncing when an older Tau Alpha core on the card blocks cue sheets—and tells you explicitly if an existing cue index on the card will be replaced by a plain one.
- **Shared library & DEV core checks.** Checks every Tau core sharing the card's library and names every core that needs an update. Reads per-core `tau-compat.json` markers on DEV builds and no longer guesses DEV cores as older releases.
- **Testing override.** Adds **Write the cue index anyway (testing)** in **Settings → General** (and `--force-cue-index` in the CLI) for test cards that also carry an older core.
