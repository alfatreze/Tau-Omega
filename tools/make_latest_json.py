#!/usr/bin/env python3
"""Builds the updater's `latest.json` from a folder of release assets:
python3 tools/make_latest_json.py <assets-dir> <tag> <repo> [notes-file] [--version <VER>]

Every updater bundle needs its `.sig` beside it. Platforms: darwin-aarch64 / darwin-x86_64
(`*aarch64*.app.tar.gz` / `*x64*.app.tar.gz`), windows-x86_64 (`*-setup.exe`), linux-x86_64
(`*.AppImage`). Refuses a missing platform or signature: a half-published update must not exist.
"""
import argparse
import datetime
import json
import pathlib

PLATFORMS = {
    "darwin-aarch64": lambda n: n.endswith(".app.tar.gz") and "aarch64" in n,
    "darwin-x86_64": lambda n: n.endswith(".app.tar.gz") and ("x64" in n or "x86_64" in n),
    "windows-x86_64": lambda n: n.endswith(".exe") and "setup" in n,
    "linux-x86_64": lambda n: n.endswith(".AppImage"),
}


def build(assets: pathlib.Path, tag: str, repo: str, notes: str = "", version: str | None = None) -> dict:
    files = sorted(p for p in assets.iterdir() if p.is_file() and not p.name.endswith(".sig"))
    platforms = {}
    for key, match in PLATFORMS.items():
        hits = [p for p in files if match(p.name)]
        if len(hits) != 1:
            raise SystemExit(f"{key}: expected exactly one bundle, found {[p.name for p in hits]}")
        sig = hits[0].with_name(hits[0].name + ".sig")
        if not sig.is_file():
            raise SystemExit(f"{key}: {hits[0].name} has no .sig (was the signing key set during the build?)")
        platforms[key] = {
            "signature": sig.read_text().strip(),
            "url": f"https://github.com/{repo}/releases/download/{tag}/{hits[0].name}",
        }
    ver = (version or tag).lstrip("v")
    return {
        "version": ver,
        "notes": notes,
        "pub_date": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "platforms": platforms,
    }


def main() -> None:
    parser = argparse.ArgumentParser(description="Generate Tauri updater latest.json from release assets")
    parser.add_argument("assets", type=pathlib.Path, help="Directory holding installer assets and .sig files")
    parser.add_argument("tag", help="GitHub release tag used in download URLs (and version unless --version is set)")
    parser.add_argument("repo", help="GitHub owner/repo (e.g. alfatreze/Tau-Omega)")
    parser.add_argument("notes_file", nargs="?", type=pathlib.Path, help="Optional Markdown notes file")
    parser.add_argument("--version", dest="version", default=None, help="Explicit updater version string")
    args = parser.parse_args()

    notes = args.notes_file.read_text(encoding="utf-8") if args.notes_file else ""
    out = build(args.assets, args.tag, args.repo, notes, version=args.version)
    (args.assets / "latest.json").write_text(json.dumps(out, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(out, indent=2))


if __name__ == "__main__":
    main()
