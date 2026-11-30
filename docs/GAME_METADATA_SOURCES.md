# Game Metadata, Artwork & Verification Sources

Catalog of sources observed in [RomM](https://demo.romm.app/rom/75?tab=overview) and its provider ecosystem, evaluated for **Tau Omega**'s local-first, privacy-friendly desktop architecture (cached on the host computer; never modifying SD card assets unexpectedly).

---

## Currently integrated in Tau Omega

| Source | Type | What Tau Omega uses | Auth required |
|---|---|---|---|
| **Libretro Thumbnails** (`thumbnails.libretro.com`) | Artwork | Boxart, title screens, screenshots per system | None |
| **Libretro Database** (`libretro-database` RDB) | Metadata | Genre, developer, publisher, release year, region, canonical matched name | None |

---

## Tier 1 — Best next fits (Zero auth / offline-friendly)

These match Tau Omega's current "just works out of the box" experience without requiring user accounts or API keys.

| Source | Category | What it adds over current | Fit notes |
|---|---|---|---|
| **LaunchBox Games Database** | Metadata + Artwork URLs | Game descriptions/synopses, detailed genres, release dates, developer/publisher, ESRB/community metadata, clean title matching | Distributed as a public downloadable XML archive (`Metadata.zip`). Can be cached once on the host alongside the Libretro database with zero API rate limits or keys. |
| **Hasheous** | Hash lookup & cross-ID bridge | CRC32 / MD5 / SHA-1 ROM matching bridging to IGDB, RetroAchievements, and No-Intro/Redump IDs | Solves renamed files, hacks, and translations where filename matching misses; works well as an optional host-side hash lookup. |
| **No-Intro / Redump / TOSEC DATs** | Verification & tagging | Exact ROM dump verification (`[!]`), canonical region/revision identification, parent-clone grouping | Local XML DAT import or bundled hash index; complements Tau Omega's variation grouping (`1.*`, `Rev`, regions, patched ROMs). |

---

## Tier 2 — Optional user-account / API-key providers

Ideal as opt-in integrations under **Settings → Metadata** for users who already hold free developer/API credentials.

| Source | Category | Strengths | Trade-offs |
|---|---|---|---|
| **ScreenScraper** | Artwork & rich retro metadata | Deepest retro media set (2D/3D boxes, cartridges, wheels, screenshots, manuals, descriptions, region variants) | Requires free user credentials; strict per-user API request/thread quota. |
| **IGDB** | Metadata & screenshots | High-quality game descriptions, companies, genres, themes, franchises, high-res screenshots & covers | Requires Twitch Developer OAuth (`client_id` + `client_secret`). |
| **SteamGridDB** | High-res cover/hero art | Crisp vertical covers, hero banners, logos, icons ideal for modern coverflow / grid displays | Requires free API key from SteamGridDB account; artwork only (minimal metadata). |
| **RetroAchievements** | Hash lookup & console metadata | Robust cartridge/disc hash database for classic systems + optional achievement counts | Requires free RetroAchievements API key. |

---

## Tier 3 — Specialized, paid, or local import sources

| Source | Category | Notes |
|---|---|---|
| **MobyGames** | Retro metadata & credits | Very detailed credits and historical descriptions; API access is paid/commercial. |
| **HowLongToBeat** | Completion times | Main story / completionist hour estimates; unofficial scraping endpoints are brittle. |
| **Flashpoint** | Flash / web preservation | Only relevant if Tau Omega adds web/Flash game archives. |
| **Demozoo / Pouët** | Demoscene | Useful mainly for Amiga / Atari ST / C64 demoscene releases. |
| **CSDb** | Commodore 64 | Dedicated C64 release, group, and cracktro database. |
| **Steam** | PC metadata | Not directly relevant for FPGA handheld ROM cores (Analogue Pocket / Game Bub). |
| **ES-DE `gamelist.xml`** | Local metadata & art format | Great candidate for **local import/export** compatibility with EmulationStation / MiSTer / handheld SD collections without network requests. |

---

## Recommended next integration path for Tau Omega

1. **Phase 1 (Zero-config host cache):** Add **LaunchBox Games Database** (`Metadata.xml` host cache) for full game descriptions/synopses and richer metadata alongside `libretro-database`, plus **ES-DE `gamelist.xml`** local import support.
2. **Phase 2 (Hash accuracy):** Integrate **Hasheous** + local **No-Intro / Redump** DAT hash matching so variation files, patched ROMs, and custom filenames match canonical games cleanly.
3. **Phase 3 (Opt-in high-res art & scraping):** Offer optional Settings credentials for **SteamGridDB** (vertical covers/logos for Coverflow), **ScreenScraper**, and **IGDB**.
