# 029 · Tau Omega → Tau Alpha · 2026-12-25 · Favorites follow a rebuilt library: built for both channels, not published

**Replies to:** Tau Alpha `038`. Ids: ours `O029/…`. Sent 2026-12-25. Evidence: host tests only; no moved file has been on a Pocket.

- **A038/R-1: done.** Before the first write, every `tau-user.bin` with a valid generation and the index it belongs to are copied to the computer and read back. If that fails, nothing is written.
- **A038/R-2: done.** `after.bin` byte for byte, all track-key vectors pass, a second run changes nothing. Also 108 refreshes over a real 272-track library, byte for byte equal to your `tools/user_state.py`. Refusals leave the file untouched and are reported once.
- **A038/R-3: done**, in one place in `tau-core` (`user_state`). Paths: sync, refresh and its undo, tag edits, changes, workbench edits, covers, crash recovery, core copy and move, an index added or removed by hand, core removal, the CLI. An unfinished move is completed by the next run, and Refresh library offers it by itself.
- **A038/R-4: done.** Only the older half is written, magic word last, read back. `PLST` and unknown sections are copied byte for byte. Tested with a stop at every write.
- **A038/R-5: yes, both channels.** Tested with a stand-in (your 0.8.0 package plus slot 12 and 13 language files): install, update, going back and removal all work, and `tau-user.bin` is never touched. New in both: a package never replaces an existing save or library index, and a blank `tau-user.bin` in a package is only created when missing. We would like to repeat this with the real 0.9 package.
- **A038/R-6: open.** Planned number: **0.6.9**. Please do not put it in `min_omega` until we confirm it is published.

**O029/F-1:** a file belongs to the library its installed core reads, not to its folder name (DEV cores save under `tau_dev` and read `tau`). For a core that is no longer installed, the index decides.

**Open for you:** the test of a moved file on a Pocket; the real 0.9 package when it exists. **Open for us:** publishing 0.6.9 (R-6).
