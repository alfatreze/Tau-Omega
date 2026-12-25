# Experimental: what is new and what does not work yet

What the Experimental builds have that the newest Stable release (0.6.10) does not, and what both got at the same time. Plain words, for the people who use the app.
Edit this in the same commit as the change it describes; each build publishes it as its notes and in **View history**.

## New
- **Ready for TAU 0.9.** The next five are also in Stable 0.6.9 and have not been tried on a Pocket yet.
- **Favorites**, a new page: see and change your favorites and playlists, and see how often you played each song. A copy is saved on this computer before each change, and you can put one back.
- Favorites and play counts from TAU 0.9 stay with your music when Tau Omega changes the library on your card.
- Lyrics for TAU 0.9: put a .lrc or .txt file next to a song, with the same name.
- The LYRICS meter of TAU 0.9 in the Meter Lab, and a theme editor that shows the colors TAU 0.9 will use.
- Playlist names on the Pocket can have 63 characters. For these and for lyrics on a card you already use, choose Refresh library once.
- **What belongs on a card:** a new tab on the Card page where you choose the collections, systems and games a card should hold. Tau Omega shows what to add, replace or remove, and changes nothing until you agree. Removals are never ticked for you, and only files Tau Omega sent itself are offered.
- "Add to a card…" on games, systems and collections in the Library. You can also keep a game off a card for good.
- Several cards can share one profile, and you can edit it while a card is away. When the card is back, a notice says how many changes there are to review.
- Back up a core's saves to this computer, with dates, and put back the ones you choose. You see which saves are newer on the card first.
- A short start guide on the Card page: open your card, install a core, add your games or music.
- Your games in one library: every system in one place, duplicates grouped, collections, covers and game details.
- A game on several discs is one title, and sending it takes every disc along. A disc's files also stay together when you delete one.
- A list of past imports, each of which you can still undo. Undo never deletes your only copy of a file.
- If the Library leaves out a file that is a game, you can say which system it is for.
- A list of the BIOS and system files your cores need, with what is there and what is missing.
- Import a mixed folder: Tau Omega sorts it, says why, shows the plan first and can undo it.
- Game Bub and DSpico cards alongside the Analogue Pocket.
- ZX Spectrum games through SpectrumDeck: tapes converted when needed, covers, and on-screen controls for the classics.
- Spectrum controls that come with Omega can be used for one game again, or replace the ones on the card when you send. Your own are kept.
- Patch games (IPS, BPS, UPS and more) into a new file. The original stays as it is.
- Choose games while the card is not plugged in, and send them when it is.
- **See which cores people like and play** (also in Stable 0.6.10). The Marketplace shows star ratings and player counts, and can sort by Most played or Highest rated. Tau Omega only reads these figures; it sends nothing about you.
- Compare cores in the Marketplace, and give Jotego arcade cores readable names on the Pocket.
- Bit, an assistant that finds games and prepares cards. It works on this computer; an online service is optional.

## Changed
- Sending many files is quicker to prepare, shows how far it is, and has a Stop button. Stop finishes the current file, and the rest stays waiting.
- If two chosen games would get the same name on the card, you are told before anything is sent.
- Two cards with the same name are no longer mixed up. Games waiting for one are not sent to the other, and Tau Omega asks when it cannot tell.
- Games you move or rename outside Tau Omega keep their mods, patches and system. A rescan recognises them and lists them.
- Rescanning the Library is much faster: only new and changed files are read, and fingerprints are kept. The first scan after updating still reads everything once.
- If a folder suddenly shows far fewer games, for example because a drive is not connected, you are asked before the list changes.
- Plainer words everywhere, and a new Help page with short answers to common tasks.
- If your card has a music core, the Card page offers to put Music in the main menu.
- Copying saves from the Library is gone. It could replace a newer save. Use Back up saves on a core's Saves page instead.
- Bit asks before it sends anything to an online service, and tells you what it sends.

## Fixed
- Meter presets now show up on TAU 0.7.5 and later (also in Stable 0.6.9). If you saved presets for such a version before, please make them again.
- Tau Gallery shows its own picture in the Marketplace, installs from its own releases and gets its own updates (also in Stable 0.6.10). Tau Omega took it for Tau.
- Installing a TAU package, or undoing one, never replaces your saves or your music library.
- An Experimental build no longer offers an older Stable release as an update when it starts. You can still switch to Stable in Settings.
- Tau 0.8.0 installs again. Earlier Experimental builds refused it.
- Patching a game never takes the place of another file, and updating a mod keeps the old one safe until the new one is ready.
- If sending to a card is interrupted, the card keeps the old file whole. Activity says how far it got and where the replaced files are.
- The question about macOS Spotlight appears on Macs only, and only on the Card page.
- Text and menus that were cut off in the Library, the music page and Settings.

## Known problems
- On Windows, telling two cards of the same name apart has not been tried on a real computer yet.
- Backing up and putting back saves has not been tried on a real card yet.
- Saves cannot be moved between a Pocket and another handheld.
- The installers are not code-signed, so macOS and Windows warn when you first open the app.
- Discs made of several files (such as CUE and BIN) can only be left in place when importing, not copied or moved.
- Converted Spectrum tapes have not all been tried on a real Pocket. They are marked as untested.
- Automatic Spectrum controls cover a built-in set of classics only, not the full list of about 4,800 games.
