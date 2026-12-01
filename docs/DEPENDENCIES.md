# Dependencies

`tau-core` is deliberately kept to a handful of small, permissive crates. It has to be embeddable in
another application (see `DECISIONS.md` D-009), and **every dependency here becomes a constraint on
every future host**. Tag parsing, cover handling and the index codec are hand-written rather than
pulled in, which is also what keeps the index byte-exact against the Python reference.

Adding one needs a reason that survives that test. `ARCHITECTURE.md` originally surveyed ~20 crates
(tokio, rusqlite, lofty, image, tracing, walkdir …); none were adopted and the lean result is the
better outcome — do not "restore" that list to match the survey.

## `tau-core` (the portable engine)

| Dependency | Purpose | Licence / review |
|---|---|---|
| `crc32fast` | Index CRC32 header and body fields | MIT OR Apache-2.0; small, widely used. |
| `sha2` | SHA-256 for sync verification, duplicate grouping, plan tokens and backup checks | MIT OR Apache-2.0; RustCrypto, widely used. |
| `serde_json` | Read-only `core.json` / `data.json` / `interact_persist.json` parsing | MIT OR Apache-2.0; small, widely used. |
| `fs4` (feature `sync` only, default features off) | Cross-platform free/total disk space for `storage::check_capacity` (`STATUS_HANDOFF.md` item 5) | MIT OR Apache-2.0. The one exception to "no dependency pulls in a subprocess or a heavy transitive graph": std has no cross-platform statvfs/GetDiskFreeSpaceEx equivalent, and getting free space any other way means either hand-rolling per-OS FFI (unix/windows raw syscalls, the same surface `fs4` already wraps) or shelling out to `df`/`dir` (which this crate's own audited "no `process::Command`" property rules out). Pulls in `rustix`+`bitflags`+`errno`+`linux-raw-sys` on Unix and `windows-sys`+`windows-link` on Windows — 7 packages, a real jump from this crate's usual "3 dependencies" — accepted deliberately (owner decision, 2026-09-23) rather than silently. `--no-default-features --features sync` keeps out its `tokio`/`async-std`/`smol` async backends and `fs-err` wrappers entirely. Only on computers: on WebAssembly (WASI) it is not built and `storage::{total_space, available_space, allocation_granularity}` answer "unsupported" (D-023). |
| `zip` (feature `deflate-flate2-zlib-rs` only, default features off) | Reads real Analogue core release package zips for `package::{inspect, plan_install, execute_install}` (`STATUS_HANDOFF.md` item 6) | MIT OR Apache-2.0. Real release zips (verified against `tau-alpha/release/alfatreze.TAU_0.4.0_2026-09-22.zip`, copied into `testdata/packages/`) are deflate-compressed, so this needs actual decompression, not just zip-structure parsing. Pulls in 7 packages (`flate2`, `zlib-rs`, `indexmap`, `hashbrown`, `equivalent`, `typed-path`, plus `zip` itself; reuses this crate's existing `crc32fast`) -- accepted deliberately (owner decision, 2026-09-23), same class of trade-off as `fs4`. The plain `deflate` feature was rejected: it also pulls in `zopfli` (a compression-only encoder, `bumpalo`+`log`+`simd-adler32`) that this read-only use never needs, since Tau Omega never creates or re-zips a package. No encryption, legacy-zip, bzip2, lzma, zstd, or timestamp features enabled. |
| `serde` (always; its derive macros are behind feature `serde`) | `Serialize`/`Deserialize` on every public data type (`PORTABILITY_AUDIT.md` P1-1, done 2026-09-22) | MIT OR Apache-2.0; already an implied dependency of `serde_json`, which every consumer of this crate already builds. Only the derive macros (`serde_derive`, `syn`) are behind the feature: the default `cargo build -p tau-core` does not compile them, `--features serde` does. The `serde` crate itself is always there (since 2026-11-11 it is a plain dependency: `name_sidecar` writes its indented JSON with the `Serialize` trait, and with `serde` optional `tau-core` alone did not build). |
| `base64` | Decoding the `TAUD1:` QR/text report payload (`taud::from_text`) | MIT OR Apache-2.0. Zero extra transitive dependencies. |
| `png` | Decoding a screenshot PNG to raw pixels for QR detection (`taud::read_qr_text`); also *encoding* a decoded `Cores/<id>/icon.bin` to PNG (`icon::decode_icon_bin`) — the same dependency, no new one added for the second use | MIT OR Apache-2.0. Pulls in ~6 packages (`bitflags`, `fdeflate`, `flate2`, `miniz_oxide`, `simd-adler32`, `adler2`; reuses this crate's existing `crc32fast`) — accepted deliberately (owner decision, 2026-09-23, confirmed via `AskUserQuestion` after measuring the real transitive cost in a scratch crate), same class of trade-off as `fs4`/`zip`. |
| `rqrr` (default features off) | Locating and reading a QR code's grid from greyscale pixels (`taud::read_qr_text`) | MIT. `default-features = false` drops its optional `image`-crate integration entirely (confirmed: `cargo add rqrr --dry-run --no-default-features` shows no `image`/`img` features), so this crate works directly off the raw greyscale buffer `png` already decoded rather than pulling in a second, heavier image-handling crate on top. Pulls in ~10 packages, including a `syn`/`quote`/`proc-macro2` chain from `g2p` (a finite-field arithmetic proc-macro) — common in the Rust ecosystem already, but real compile-time cost, accepted the same way as `png` above. |
| `zune-jpeg` | Decoding a JPEG cover for `image::encode_cover_pal256` (the source image, not the `TIM1` output) | MIT OR Apache-2.0. Measured in a scratch crate (`cargo add zune-jpeg --dry-run` then `cargo tree`) before adding: exactly one transitive dependency, `zune-core`. Pure Rust, no C/FFI — the deliberate alternative to the much heavier general-purpose `image` crate this project's own `ARCHITECTURE.md` survey already rejected. Reused `png` (already a dependency, via `taud`/`icon`) for the PNG-cover decode path rather than adding a second PNG decoder. |
| `resize` (default features off), `rgb` (default features off) | Proportional Lanczos3 resize of a decoded cover to the `TIM1` container's target size (`image::encode_pal256_bytes`), matching `tau_image.py`'s own Lanczos scaling (D-I02) | MIT (both). `resize`'s default features pull in `rayon` (a thread pool) for parallel resizing of a single small (≤ a few hundred px) cover, which is unnecessary work for a one-shot encode; `default-features = false` drops it, leaving only `rgb` (a plain pixel-type crate, zero further transitive dependencies — confirmed via `cargo tree`). `rgb` is added directly (not just relied on transitively) because naming its `RGB8` type in this crate's own code requires it as a direct dependency, not merely present in the lockfile. |

`ErrorCode` and the fieldless enums (`WarningCode`, `CopyState`, `DifferenceState`, `IndexStatus`,
`Stage`) do not use the derive's default wire shape: `ErrorCode` has a hand-written
`Serialize`/`Deserialize` pair so it stays the plain `u16` every hand-written boundary (CLI exit
codes, the Tauri adapter's former `ApiError`) already used, and the fieldless enums use
`#[serde(rename_all = "snake_case")]` so they match `WarningCode::as_str()` and the hand-written wire
strings (`"only_left"`, `"new"`, …) that predate this feature, rather than the derive's own PascalCase
default. Checked by `crates/tau-core/tests/serde_feature.rs` (only compiled with `--features serde`).

## `tau-engine` (pure portable core, `M1 · v0.7`, `D-027`)

| Dependency | Purpose | Licence / review |
|---|---|---|
| `serde`, `serde_json` | Schema types and manifest serialization | MIT OR Apache-2.0. Already shared across workspace. |
| `ts-rs` (`10.1.0`, optional `ts` feature only) | Exports canonical Rust domain structs/enums directly to TypeScript (`ui/src/lib/generated/`) | MIT. **Never compiled in default, release, or WASI builds** (`--features ts` for typegen tests only). |

## `tau-host` (desktop host runtime, `M1 · v0.7`, `D-027`)

| Dependency | Purpose | Licence / review |
|---|---|---|
| `rusqlite` (`0.32.1`, `bundled` feature) | Unified Host SQLite store for KV state, Activity durability records, 4-level policies, and library sources | MIT (`rusqlite` + public-domain SQLite via `libsqlite3-sys`). Bundled C build avoids external system SQLite requirements across macOS/Windows/Linux CI. |
| `keyring` (`3.6.3`, OS-native features only) | Secure credential vault (`apple-native`, `windows-native`, `linux-native`) for RomM / external provider tokens | MIT OR Apache-2.0. Uses `linux-native` (`linux-keyutils`, zero D-Bus/libsecret system dependency on CI), Apple Security framework on macOS, and Windows Credential Manager. |

## `fuzz/` (not part of the portable engine, not built by default)

A standalone `cargo-fuzz` workspace (its own `[workspace]`, so the main build's dependency graph is
untouched — verified `cargo metadata` from the repo root lists only `tau-core`/`tau-cli`/
`tau-testkit`) targeting `tau_core::parse` (`PORTABILITY_AUDIT.md` P2-2). `libfuzzer-sys` is its
only dependency, scoped entirely to `fuzz/`. Needs the separate `cargo-fuzz` tool and, at the time
of writing, a nightly toolchain for coverage instrumentation — neither is assumed to be available
in every environment this repository is built in, so it was written and reviewed but not run here.
The always-runnable complement, `crates/tau-core/tests/fuzz_lite.rs`, is part of the normal
dependency-free `cargo test` run and found no panics across 9,000 CRC-valid-but-corrupted trials
against three real fixtures.

## Front-ends (not part of the portable engine)

| Dependency | Purpose | Licence / review |
|---|---|---|
| `tauri` 2, `tauri-plugin-dialog` | Desktop shell and native file pickers | MIT OR Apache-2.0. Ships in the macOS bundle today. |
| `base64` (src-tauri only) | Encoding a screenshot's bytes as a `data:` URL for `read_image_data_url`, so the Settings screenshot gallery can show the real image inline | MIT OR Apache-2.0. Already resolved in the workspace lockfile via `tau-core`'s own `base64` dependency (`taud`), so this adds zero new transitive crates -- a presentation-only pass-through kept in the Tauri adapter rather than `tau-core`, since it has no domain logic (which file is valid is already `list_screenshots`'s decision). Deliberately not using Tauri's asset protocol (`convertFileSrc`), which would need broadening the webview's filesystem access via a capability/scope change for arbitrary card paths; this keeps that surface at zero. |
| Svelte, Vite, TypeScript, `@tauri-apps/api` | UI build and Tauri bridge | MIT. |

`libc` (src-tauri only, `cfg(unix)`): already compiled through `sha2` (cpufeatures), `rustix` and `errno`, so no new
compile cost. Used only by `src-tauri/src/cacheflush.rs` for the call that drops a file's cached pages
(`docs/PERFORMANCE_AUDIT.md`, "Cache experiment"). `tau-core` still forbids `unsafe` and has no `libc`.

No new crate for connection detection (`detect_connection` in `src-tauri/src/device.rs`, `docs/FIRMWARE_UPDATE_SPEC.md` section 5; named `connection_kind` before the 2026-10-02 integration): it shells out to
macOS's own always-present `diskutil`/`ioreg` (`std::process::Command`, `src-tauri` only) rather than
add an IOKit-binding dependency for one host-specific detection. This is real host-specific I/O with
no domain logic, matching the existing `list_mounted_cards` split (host-specific checks live in
`src-tauri`, never `tau-core`, which stays free of any `process::Command` use as its own audited
property already states); macOS-only, every other OS returns `Other` rather than guessing at an
unverified detection method for that platform.

`ureq` 3 (default features: rustls with the bundled Mozilla roots, gzip), **`src-tauri` only**, added 2026-10-08 for the GitHub update check (`src-tauri/src/updates.rs`, the only network code in the app). Blocking, no async runtime, no OpenSSL or system TLS. Real cost, measured: **+15 crates** (`ring`, `rustls`, `rustls-webpki`, `webpki-roots`, `ureq-proto`, `httparse`, `subtle`, `untrusted`, `zeroize` and friends) and the release binary grew from 15.8 MB to 18.1 MB (about +2 MB). `reqwest`/`hyper` are in `src-tauri/Cargo.lock` but not in the macOS build tree (and would need their own TLS and an async runtime); `tauri-plugin-http` would pull `reqwest`. All judgement (is it newer, is a download trustworthy) is in `tau_core::release_check`, which has no network dependency; fetches are restricted to the Tau release API and `github.com/alfatreze/Tau-Alpha/releases/download/`, size-capped, and every zip is verified against the release's `SHA256SUMS.txt` before it is saved.

`deunicode` 1.6.2 (BSD-3-Clause) and `unicode-normalization` 0.1.26 (MIT OR Apache-2.0, with Unicode data under Unicode-3.0; pulls `tinyvec`, Zlib OR Apache-2.0 OR MIT), **`tau-core`**, added 2026-11-07 with the owner's yes (option A) for the card name rules (`card_name`, Tau Alpha `CARD_NAME_RULES.md`): `deunicode` is the transliteration table (Cyrillic, Greek, CJK to ASCII; pure Rust, no data downloaded at run time, no network), `unicode-normalization` is NFC/NFKD (rule 1, display text, sort key, the sidecar). Both resolved from the local cargo cache (no new download beyond the three crates). Cost: three small crates, no `unsafe`. Limit: `deunicode` has no Japanese reader, so kanji come out as Chinese; the reference uses `pykakasi`/`anyascii` (installed tools there). The shared guarantee is the rules and the code page 437 bytes, not the table (rule text and message 006).

`tau-cli` has no dependency beyond `tau-core`, which is the check that the engine really is
front-end independent — if the CLI ever needs something the engine can't give it, that is a signal.

## Licence boundary

Tau Omega is **MIT OR Apache-2.0**. Integration targets are copyleft (Pocket Sync is AGPL-3.0), so
code may flow from here to there but **never the reverse** — see `DECISIONS.md` D-010.
