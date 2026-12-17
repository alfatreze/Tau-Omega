# Tau Omega 0.6.6

This update adds support for **cue sheets and chapters** in your Tau music library.

## What's new

- **Cue sheets.** A single-file album image (FLAC with a `.cue` sheet, or a FLAC with the cue sheet inside it) now shows up on the Pocket as separate tracks. Omega copies the `.cue` file along with the music and keeps it pointing at the right file, even when a name has to be changed for the Pocket.
- **Audiobook chapters.** MP3 files with chapters keep them in the library index, so the player can jump between chapters.
- **Safe with older Tau Alpha.** If the card is running a Tau Alpha version that does not understand cue sheets yet, Omega keeps the library as plain files and tells you to update Tau Alpha. Nothing is lost; refresh the library after updating.
- **No more silent downgrades.** A library already built with cue sheets is no longer treated as damaged or rewritten as a plain one.
