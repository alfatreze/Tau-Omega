# Experimental: what is new and what does not work yet

What the Experimental builds have that the newest Stable release (0.6.8) does not. Plain words, for the people who use the app.
Edit this in the same commit as the change it describes; each build publishes it as its notes and in **View history**.

## New
- Your games in one library: every system in one place, duplicates grouped, collections, covers and game details.
- Import a mixed folder: Tau Omega sorts it, says why, shows the plan first and can undo it.
- Game Bub and DSpico cards alongside the Analogue Pocket.
- ZX Spectrum games through SpectrumDeck: tapes converted when needed, covers, and on-screen controls for the classics.
- Patch games (IPS, BPS, UPS and more) into a new file. The original stays as it is.
- Choose games while the card is not plugged in, and send them when it is.
- Compare cores in the Marketplace, and give Jotego arcade cores readable names on the Pocket.
- Bit, an assistant that finds games and prepares cards. It works on this computer; an online service is optional.

## Changed
- Copying saves from the Library is switched off. It could replace a newer save. Backing up and restoring saves will take its place.
- Bit asks before it sends anything to an online service, and tells you what it sends.

## Fixed
- Tau 0.8.0 installs again. Earlier Experimental builds refused it.
- Patching a game never takes the place of another file, and updating a mod keeps the old one safe until the new one is ready.
- If sending to a card is interrupted, the card keeps the old file whole. Activity says how far it got and where the replaced files are.
- The question about macOS Spotlight no longer appears on Windows and Linux.

## Known problems
- The installers are not code-signed, so macOS and Windows warn when you first open the app.
- Games on several discs are not grouped into one game yet.
- An import can only be undone from its report, right after it.
- Converted Spectrum tapes have not all been tried on a real Pocket. They are marked as untested.
- Automatic Spectrum controls cover a built-in set of classics only.
