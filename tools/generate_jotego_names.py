#!/usr/bin/env python3
"""Generate crates/tau-core/data/jotego_names.json for Tau Omega.

Combines three data sources:
  1. Cached openFPGA Library cores.json (canonical list of all jotego.jt* cores)
  2. Cached dyreschlock arcade platform-images zip (Platforms/jt*.json metadata)
  3. Live jotego/jtbin game lists (only_main_titles.md + game_list.md)

Applies a small curated corrections table to fix upstream slips, normalize
manufacturers, and enforce consistent naming:
  - 1 game      -> clean game title (e.g. "Bionic Commando", "Bubble Bobble")
  - 2-3 games   -> "A / B" or clean series/board title
  - 4+ games    -> clean hardware/board name (e.g. "Capcom CPS-1", "Sega System 16B")
"""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
import urllib.request
import zipfile
from pathlib import Path
from typing import Any

APP_CACHE = Path.home() / "Library/Caches/dev.tau.omega"
DEFAULT_CORES_JSON = APP_CACHE / "marketplace/cores.json"
DEFAULT_DYRESCHLOCK_ZIP = (
    APP_CACHE
    / "image-packs/packs/dyreschlock_pocket-platform-images_arcade.zip"
)
DEFAULT_OUTPUT = (
    Path(__file__).resolve().parent.parent
    / "crates"
    / "tau-core"
    / "data"
    / "jotego_names.json"
)

JTBIN_MAIN_TITLES_URL = (
    "https://raw.githubusercontent.com/jotego/jtbin/master/only_main_titles.md"
)
JTBIN_GAME_LIST_URL = (
    "https://raw.githubusercontent.com/jotego/jtbin/master/game_list.md"
)

MANUFACTURER_NORMALIZATION: dict[str, str] = {
    "Capcom Co., Ltd.": "Capcom",
    "SETA Corporation": "SETA",
    "TAD Corporation": "TAD",
    "Toaplan / Taito Corporation": "Toaplan / Taito",
    "Technōs Japan / Taito": "Technos Japan / Taito",
    "Technōs Japan / Data East": "Technos Japan / Data East",
    "Technos America": "Technos Japan",
    "Mitchell Corp.": "Mitchell / Capcom",
}

# Curated overrides: fixes upstream dyreschlock slips, fills the 4 cores missing
# from the arcade pack, and applies consistent board / multi-game titles.
CURATED_OVERRIDES: dict[str, dict[str, Any]] = {
    # --- Missing from dyreschlock arcade pack ---
    "jtngp": {
        "name": "Neo Geo Pocket",
        "manufacturer": "SNK",
        "year": 1998,
        "category": "Handheld",
        "games": [],
    },
    "jtngpc": {
        "name": "Neo Geo Pocket Color",
        "manufacturer": "SNK",
        "year": 1999,
        "category": "Handheld",
        "games": [],
    },
    "jtpole": {
        "name": "Pole Position",
        "manufacturer": "Namco",
        "year": 1982,
        "category": "Arcade",
    },
    "jtsys1": {
        "name": "Sega System 1",
        "manufacturer": "Sega",
        "year": 1983,
        "category": "Arcade Multi",
    },
    "jtsuratk": {
        "name": "Surprise Attack",
        "manufacturer": "Konami",
        "year": 1990,
        "category": "Arcade",
        "extra_games": ["Surprise Attack"],
    },
    # --- Upstream metadata corrections ---
    "jtbubl": {
        "name": "Bubble Bobble",
        "manufacturer": "Taito",
        "year": 1986,
        "category": "Arcade",
    },
    "jtvigil": {
        "name": "Vigilante",
        "manufacturer": "Irem",
        "year": 1988,
        "category": "Arcade",
    },
    "jtkunio": {
        "name": "Renegade",
        "manufacturer": "Technos Japan",
        "year": 1986,
        "category": "Arcade",
        "extra_games": ["Nekketsu Kouha Kunio-kun"],
    },
    "jtgunsmk": {
        "name": "Gun.Smoke",
    },
    "jtrumble": {
        "name": "The Speed Rumbler",
    },
    "jtdd": {
        "manufacturer": "Technos Japan",
    },
    "jtdd2": {
        "manufacturer": "Technos Japan",
    },
    "jtmeikyu": {
        "extra_games": ["Kickle Cubicle"],
    },
    "jtgng": {
        "extra_games": ["Ghosts 'n Goblins"],
    },
    # --- 4+ game hardware / board cores ---
    "jtcps1": {
        "name": "Capcom CPS-1",
        "category": "Arcade Multi",
        "extra_games": ["Ghouls 'n Ghosts"],
    },
    "jtcps15": {
        "name": "Capcom CPS-1.5",
        "category": "Arcade Multi",
    },
    "jtcps2": {
        "name": "Capcom CPS-2",
        "category": "Arcade Multi",
    },
    "jtshouse": {
        "name": "Namco System 1",
        "category": "Arcade Multi",
        "extra_games": ["Splatterhouse"],
    },
    "jtaliens": {
        "name": "Konami Aliens Hardware",
        "category": "Arcade Multi",
    },
    "jttmnt": {
        "name": "Konami TMNT Hardware",
        "category": "Arcade Multi",
    },
    "jtriders": {
        "name": "Konami Sunset Riders Hardware",
        "category": "Arcade Multi",
    },
    "jtkiwi": {
        "name": "Taito New Zealand Story Hardware",
        "category": "Arcade Multi",
    },
    "jtflstory": {
        "name": "Taito Fairyland Story Hardware",
        "category": "Arcade Multi",
    },
    "jtpang": {
        "name": "Mitchell Pang Hardware",
        "manufacturer": "Mitchell / Capcom",
        "category": "Arcade Multi",
    },
    "jtrastan": {
        "name": "Taito Rastan Hardware",
        "category": "Arcade Multi",
    },
    # --- 2-3 game cores ("A / B" or clean series/board title) ---
    "jt1942": {
        "name": "1942 / Vulgus / Higemaru",
        "category": "Arcade Multi",
    },
    "jt1943": {
        "name": "1943: The Battle of Midway",
    },
    "jtarblst": {
        "name": "Arbalester / Meta Fox",
    },
    "jtcop": {
        "name": "RoboCop / Hippodrome",
    },
    "jtgaiden": {
        "name": "Ninja Gaiden / Tecmo Knight",
    },
    "jtharier": {
        "name": "Sega Space Harrier / Hang-On",
        "category": "Arcade Multi",
    },
    "jtkarnov": {
        "name": "Karnov / Chelnov / Wonder Planet",
    },
    "jtktiger": {
        "name": "Twin Cobra / Flying Shark",
    },
    "jtninja": {
        "name": "Bad Dudes / Heavy Barrel",
    },
    "jtoutrun": {
        "name": "Out Run / Turbo Out Run",
    },
    "jtparoda": {
        "name": "Parodius Da! / Surprise Attack",
    },
    "jtroadf": {
        "name": "Road Fighter / Hyper Sports",
    },
    "jtsectnz": {
        "name": "Section Z / Legendary Wings",
    },
    "jtsimson": {
        "name": "The Simpsons / Vendetta",
    },
    "jtskykid": {
        "name": "Sky Kid / Dragon Buster",
    },
    "jtslyspy": {
        "name": "Sly Spy / Boulder Dash",
    },
    "jttoki": {
        "name": "Toki / Cabal",
    },
    "jttora": {
        "name": "Tiger Road / F-1 Dream",
    },
    "jttrojan": {
        "name": "Trojan / Avengers",
    },
    "jtwc": {
        "name": "Tehkan World Cup / Gridiron Fight",
    },
}

_BOOTLEG_OR_HACK_RE = re.compile(r"\b(bootleg|hack|decryption|decrypted)\b", re.I)


def fetch_text(url: str) -> str:
    try:
        req = urllib.request.Request(url, headers={"User-Agent": "tau-omega-generator/1.0"})
        with urllib.request.urlopen(req, timeout=20) as resp:
            return resp.read().decode("utf-8")
    except Exception:
        # macOS python.org installs sometimes lack system CA certs; fall back to curl.
        return subprocess.check_output(["curl", "-fsSL", url]).decode("utf-8")


def clean_game_title(raw: str) -> str:
    title = raw.strip()
    while title and title[-1] in (")", "]"):
        close_ch = title[-1]
        open_ch = "(" if close_ch == ")" else "["
        depth = 0
        start = -1
        for i in range(len(title) - 1, -1, -1):
            ch = title[i]
            if ch == close_ch:
                depth += 1
            elif ch == open_ch:
                depth -= 1
                if depth == 0:
                    start = i
                    break
        if start <= 0:
            break
        title = title[:start].strip()
    return title


def parse_jtbin_markdown(md: str, *, skip_bootlegs: bool = False) -> dict[str, list[str]]:
    by_core: dict[str, list[str]] = {}
    for line in md.splitlines():
        if not line.startswith("|") or line.startswith("|---") or line.startswith("| Core"):
            continue
        parts = [p.strip() for p in line.split("|")[1:-1]]
        if len(parts) < 2:
            continue
        core_short, raw_title = parts[0].lower(), parts[1]
        if skip_bootlegs and _BOOTLEG_OR_HACK_RE.search(raw_title):
            continue
        slug = core_short if core_short.startswith("jt") else f"jt{core_short}"
        cleaned = clean_game_title(raw_title)
        if cleaned:
            by_core.setdefault(slug, []).append(cleaned)
    return by_core


def deduplicate_titles(titles: list[str]) -> list[str]:
    seen: dict[str, str] = {}
    for t in titles:
        t = t.strip()
        if not t:
            continue
        key = t.casefold()
        if key not in seen:
            seen[key] = t
    return sorted(seen.values(), key=lambda s: s.casefold())


def load_jotego_slugs(cores_json: Path) -> list[str]:
    data = json.loads(cores_json.read_text(encoding="utf-8"))
    slugs: set[str] = set()
    for item in data.get("data", []):
        cid = str(item.get("id", ""))
        if not cid.lower().startswith("jotego."):
            continue
        releases = [r for r in item.get("releases", []) if r.get("core")]
        pids = (
            releases[0].get("core", {}).get("metadata", {}).get("platform_ids", [])
            if releases
            else []
        )
        slug = (pids[0] if pids else cid.split(".", 1)[1]).lower()
        slugs.add(slug)
    return sorted(slugs)


def load_dyreschlock(zip_path: Path) -> dict[str, dict[str, Any]]:
    out: dict[str, dict[str, Any]] = {}
    with zipfile.ZipFile(zip_path, "r") as zf:
        for name in zf.namelist():
            low = name.lower()
            if not (low.startswith("platforms/jt") and low.endswith(".json")):
                continue
            raw = json.loads(zf.read(name).decode("utf-8"))
            plat = raw.get("platform", raw)
            slug = name.split("/")[-1][:-5].lower()
            out[slug] = plat
    return out


def normalize_manufacturer(mfr: str) -> str:
    mfr = mfr.strip()
    return MANUFACTURER_NORMALIZATION.get(mfr, mfr)


def build_entries(
    slugs: list[str],
    dyreschlock: dict[str, dict[str, Any]],
    main_titles: dict[str, list[str]],
    all_titles: dict[str, list[str]],
) -> list[dict[str, Any]]:
    entries: list[dict[str, Any]] = []
    for slug in slugs:
        dyre = dyreschlock.get(slug, {})
        override = CURATED_OVERRIDES.get(slug, {})

        name = str(override.get("name") or dyre.get("name") or "").strip()
        manufacturer = normalize_manufacturer(
            str(override.get("manufacturer") or dyre.get("manufacturer") or "")
        )
        year = int(override.get("year") or dyre.get("year") or 0)
        category = str(override.get("category") or dyre.get("category") or "Arcade").strip()

        if "games" in override:
            games = deduplicate_titles(list(override["games"]))
        else:
            combined = list(main_titles.get(slug, [])) + list(all_titles.get(slug, []))
            combined.extend(override.get("extra_games", []))
            games = deduplicate_titles(combined)

        if not name or not manufacturer or year <= 1970:
            raise ValueError(
                f"Incomplete metadata for {slug}: name={name!r}, "
                f"manufacturer={manufacturer!r}, year={year}"
            )

        entries.append(
            {
                "slug": slug,
                "name": name,
                "manufacturer": manufacturer,
                "year": year,
                "category": category,
                "games": games,
            }
        )
    return entries


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cores", type=Path, default=DEFAULT_CORES_JSON)
    parser.add_argument("--dyreschlock", type=Path, default=DEFAULT_DYRESCHLOCK_ZIP)
    parser.add_argument("--output", type=Path, default=DEFAULT_OUTPUT)
    args = parser.parse_args()

    slugs = load_jotego_slugs(args.cores)
    dyreschlock = load_dyreschlock(args.dyreschlock)
    main_titles = parse_jtbin_markdown(fetch_text(JTBIN_MAIN_TITLES_URL))
    all_titles = parse_jtbin_markdown(
        fetch_text(JTBIN_GAME_LIST_URL), skip_bootlegs=True
    )

    entries = build_entries(slugs, dyreschlock, main_titles, all_titles)

    args.output.parent.mkdir(parents=True, exist_ok=True)
    # Compact single-line-per-entry JSON keeps diffs clean and embedded size small.
    lines = ["["]
    for idx, entry in enumerate(entries):
        suffix = "," if idx + 1 < len(entries) else ""
        lines.append(
            "  " + json.dumps(entry, ensure_ascii=False, separators=(",", ":")) + suffix
        )
    lines.append("]")
    args.output.write_text("\n".join(lines) + "\n", encoding="utf-8")

    total_games = sum(len(e["games"]) for e in entries)
    print(
        f"Wrote {len(entries)} Jotego cores ({total_games} indexed game titles) "
        f"to {args.output}"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
