#!/usr/bin/env python3
"""Computes the strictly increasing Experimental channel semver pre-release version:
<base>-experimental.<run_number>

Reads `releases/dev-builds/TARGET` when present (e.g. `0.7.0`), otherwise bumps the patch
digit of `src-tauri/tauri.conf.json`.
"""
import argparse
import json
import os
import pathlib
import re


ROOT = pathlib.Path(__file__).resolve().parent.parent
SEMVER_CORE_RE = re.compile(r"^(\d+)\.(\d+)\.(\d+)$")


def base_version(root: pathlib.Path = ROOT) -> str:
    target_file = root / "releases" / "dev-builds" / "TARGET"
    if target_file.is_file():
        candidate = target_file.read_text(encoding="utf-8").strip()
        if SEMVER_CORE_RE.match(candidate):
            return candidate

    conf = json.loads((root / "src-tauri" / "tauri.conf.json").read_text(encoding="utf-8"))
    raw = str(conf.get("version", "")).split("-", 1)[0].strip()
    m = SEMVER_CORE_RE.match(raw)
    if not m:
        raise SystemExit(f"Unsupported base version in tauri.conf.json: {raw!r}")
    major, minor, patch = int(m.group(1)), int(m.group(2)), int(m.group(3))
    return f"{major}.{minor}.{patch + 1}"


def experimental_version(run_number: int, root: pathlib.Path = ROOT) -> str:
    if run_number < 1:
        raise SystemExit(f"run-number must be >= 1, got {run_number}")
    return f"{base_version(root)}-experimental.{run_number}"


def main() -> None:
    parser = argparse.ArgumentParser(description="Compute Experimental build semver version")
    parser.add_argument(
        "--run-number",
        type=int,
        default=int(os.environ.get("GITHUB_RUN_NUMBER", "1")),
        help="Monotonic CI run number (default: GITHUB_RUN_NUMBER or 1)",
    )
    args = parser.parse_args()
    print(experimental_version(args.run_number))


if __name__ == "__main__":
    main()
