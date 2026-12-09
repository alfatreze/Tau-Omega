# File types and core capabilities

How Omega answers "what is this file?" and "what can this core do?" (D-040). Every feature asks the same model.

## Kinds of knowledge

| Knowledge | Where it is declared | Examples |
|---|---|---|
| **Systems** | `tau-engine/src/platforms.rs` | Systems, their folder names and usual extensions |
| **Plugins** | manifests in `tau-modules` | Extra file types and folder names for a system, screens, quirks of a core its own files do not state |
| **Game databases** | `tau-engine/src/gamedb.rs` lists them; downloaded copies on this computer | An exact copy's system and name (D-041) |
| **Cores** | the core's own files on a card | The types its file slots load, whether it takes a library, a playlist or audio |

The user's choices sit above all three.

## What system is this file?

One resolver, `tau-engine/src/filetypes.rs`, used by the library scan, imports, patch results, Identify and the
enrichers. Nothing else may decide it: reading more about a file stores names and fingerprints, and asks the resolver
again for the system, which can add or correct one but never remove it. In order:

1. **The user's choice** for the file, else for the nearest folder above it, else for the whole source.
2. **A game database match** of this exact file (see below).
3. **The file's contents**, for extensions the name cannot settle (shared or generic ones).
   Contents include the first bytes of Spectrum tape and snapshot files (TZX, PZX, SZX, CSW), whatever the name.
4. **A folder named after a system** that takes the extension. Containers (`zip`, `7z`) belong to whatever system
   folder holds them. Plugins add folder names (a folder called `SpectrumDeck` is a Spectrum folder).
   A ZIP the folders do not settle is filed by the names inside it, read from its table of contents without
   unpacking: only when every game file inside points to the same system (a `.bin` inside, or two systems, settles
   nothing). 7z is not read.
5. **The extension alone**, only when it settles it: one system claims it, or the system table names a usual owner.
   Containers and generic types (`zip`, `bin`, `iso`, `img`, `vhd`, `rom`, `chd`, `cue`, `wav`) never settle anything
   alone. Neither do vague endings that other software uses far more (`sv`, `st`, `gen`, `min`, `col`, `exe`, `com`,
   `cmd`, `crt`, `do`, `po`, `hex`, `car`, `int`): they need a folder, the contents, a database match or the user.
6. Otherwise **unknown**. Omega never guesses a destination for an unknown file.

### Suggestions

Unknown files never get a guess. Where a folder holds at least two filed files and four in five of them are one
system, the Files screen suggests that system for the folder's unfiled files, with the reason ("3 of 3 filed files
here are Nintendo DS"). Accepting stores an ordinary choice; asking files nothing.

### Claims and their weight

- The system table and plugin manifests are **declared** claims. They are the same on every computer.
- Cores seen on the user's cards are **observed** claims. They only count for an extension nothing declares, so
  installing a core can never change how an already-understood file is filed. They are remembered, so a result does
  not depend on whether the card is plugged in.
- A core's types are those of slots the user loads: not saves, not fixed file names such as a BIOS.

### Files that are not games

A file is listed when a system, plugin or seen core uses its type, or when its contents, a database or the user filed
it. Documents, pictures, saves, patches and playlists are not listed. Audio files are listed only when a folder or a
choice puts them in a system that takes them (a WAV tape in a Spectrum folder); music is not an unknown game.

A ZIP is left out when its table of contents shows only documents, pictures, music and other everyday files, even in a
system folder. Unfamiliar names inside count as possible games (arcade sets are full of them), as does a type the
folder's system takes. A ZIP that cannot be read, and 7z, stay listed.

### BIOS and boot files

`filetypes::is_system_file` tells them from the path: a `bios` folder, a `[BIOS]` name, a `.bin` or `.rom` with the
word `bios`, and a few well-known names. They stay in the file list with a BIOS label, are not counted as waiting for a
system, are not part of folder suggestions and do not appear among a platform's games.

### The user's choice

Stored by itself (`file_system_choices`), never inferred from a previous scan result. A rescan applies the current
rules plus the choices, so a corrected rule takes effect and a choice is never lost.

## Importing

An import (D-042) judges each file with the same step as a scan (`tau_providers::evaluate`), then groups it by how sure
the verdict is (`tau-engine/src/intake.rs`): the user's earlier choice, a database match or the contents are
**certain**; agreeing folder, type or ZIP contents are **likely**; a missing or disputed system **needs you**. Disc
sets, BIOS and boot files, files already in the library and everything else are groups of their own, so the counts add
up to every file looked at. Saves and pictures with a game's name go where the game goes. A system the user picks in the
review is stored as their choice only where the file's new place would not say it.

A library scan records what it saw and did not list (kept out by an import, document, audio, unused type, ZIP with no
game); the Files screen shows the count and the reasons.

## Fingerprints and the network

Sending a file's fingerprint online needs the user's setting (D-037). In code, the lookup takes a `HashLookupConsent`
that only a turned-on configuration can produce, so Identify, scans and artwork search cannot send one without it.

## Game databases

Off until turned on. The user sees which lists the unmatched files could be in and about how large they are, then
starts the check; only list names go out. A file is matched by size and CRC-32, as it is and past a header; a ZIP by
what its table says about the files inside. Lists tried for a file are those of its current system and of every system
that claims its type. If the matches name several systems, the current one is kept if it is among them; otherwise
nothing is decided. Matches are stored apart (`database_matches`) and hold while the file's size and date are unchanged.
Only exact copies match.

## What can this core take?

`filetypes::loadable` reads a core's slots. The core's file screen and Library "Send to card" warn from the same list
when a core does not name a file's type. A warning, never a block: a core may read more than it declares.

A plugin library is different: its manifest lists what the library takes, including types it converts first.

## Music

- Which cores play music, and which screens they get, comes only from plugin manifests matched against core facts.
  The interface holds no core names.
- A core that declares audio files but matches no music plugin gets the **generic music plugin** (a fallback: it
  applies only when nothing more specific offers the same section).
- The audio types Omega can put on a card are listed once, `filetypes::PLAYABLE_AUDIO`.
- Limits a core documents but does not declare (playlist length) are declared in its plugin's manifest.

Tau's library index, sync, release channels and package rules are Tau's own and stay inside Tau code (D-033).

## Enforced by

- The detection functions live only in `filetypes`; `platforms` has no way to ask about a file.
- Tests that scan real folders, including every format each plugin declares.
- A test and the UI audit that reject a second audio list and core names in the music screens.
