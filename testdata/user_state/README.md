# The player's own data (`tau-user.bin`): example files from Tau Alpha

Byte copies, read-only from Tau Alpha branch `rtl-0.9`, commit `3b1f174b`, as message A038 allows (pinned 2026-12-25). `.gitattributes` keeps their bytes. Used by `crates/tau-core/src/user_state/`: moving `before.bin` from `old.tdb` to `new.tdb` must give `after.bin` byte for byte. Do not regenerate them here.

| File | From | SHA-256 |
|---|---|---|
| `before.bin` | `docs/research/user_state/` | `68e5313b70c60cf3eeb4a7fcf91e7c41027fa53939fdf27bba072b78721d3d9f` |
| `old.tdb` | `docs/research/user_state/` | `80685efe92c1d44cf8f86d8058d085196a1a9116b2882267b32fd3174eadae2f` |
| `new.tdb` | `docs/research/user_state/` | `8a5db8314e4e00e0e91acc813eabd7dd4383727a6767c2fd9e32b0b5039f7a88` |
| `after.bin` | `docs/research/user_state/` | `4e76cc9bb6988819ce7b02b7de17055a5fcddefb89831ed0982986d16387a8b3` |
| `golden_vectors.json` | `docs/research/track_key/` | `98432303fe925a155ae6d06651f57f576de62fefcf3d843cb5c2c0a2380e8526` |

`edits/` (their message 042, commit `d24ae64c`): thirteen edits made one after another on `after.bin` with `new.tdb`; the SHA-256 of the whole file after each must match.

| File | From | SHA-256 |
|---|---|---|
| `edits/steps.json` | `docs/research/user_state/edits/` | `9192a2a25ed042b616c62cf05de3a7178824851867421aa1f4457f0d0168f080` |
| `edits/backup.bin` | `docs/research/user_state/edits/` | `ba248af00c0c13ab686f43c58f18091e1e4008dd44b5e2933b3745454fcce12a` |
| `edits/edited.bin` | `docs/research/user_state/edits/` | `0ead1d80a8411896007073ae37ac41ff5954c6a817229232b8bb94b35c319a33` |
