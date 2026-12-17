# Tau Omega 0.6.7

This update refines cue-sheet and chapter support based on real-card testing with Tau Alpha.

## What's new

- **Plan-time cue warnings.** Omega now warns before syncing when an older Tau Alpha core on the card blocks cue sheets—and tells you explicitly if an existing cue index on the card will be replaced by a plain one.
- **Shared library & DEV core support.** Checks every Tau core sharing the card's library and names every core that needs an update. Reads per-core `tau-compat.json` markers on DEV builds and no longer guesses DEV cores as older releases.
- **Testing override.** Adds **Write the cue index anyway (testing)** in **Settings → General** (and `--force-cue-index` in the CLI) for test cards that also carry an older core.
- **MP3 chapters match Tau Alpha.** Keeps MP3 cue sheets plain and only uses ID3 chapters on constant-bitrate MP3s (where Pocket seeking lands accurately), warning when a variable-bitrate file's chapters are skipped.
