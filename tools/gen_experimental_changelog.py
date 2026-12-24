#!/usr/bin/env python3
"""Generates Experimental release notes (Markdown) and full update history (changelog.json)
from the hand-written `docs/EXPERIMENTAL_NOTES.md` plus `docs/RELEASE_NOTES_*.md`.
"""
import argparse
import datetime
import json
import pathlib
import re
import subprocess


SEMVER_TAG_RE = re.compile(r"^v(\d+)\.(\d+)\.(\d+)$")
RELEASE_FILE_RE = re.compile(r"^RELEASE_NOTES_(\d+\.\d+\.\d+)\.md$")

# Heading in EXPERIMENTAL_NOTES.md -> section of changelog.json. The keys are fixed: published apps read them.
HEADINGS = {"New": "added", "Changed": "changed", "Fixed": "fixed", "Known problems": "other"}


def git_output(args: list[str], cwd: pathlib.Path) -> str:
    res = subprocess.run(["git", *args], cwd=cwd, capture_output=True, text=True, check=False)
    if res.returncode != 0:
        return ""
    return res.stdout.strip()


def latest_stable_tag(cwd: pathlib.Path) -> str:
    raw = git_output(["tag", "-l", "v*", "--sort=-version:refname"], cwd)
    for line in raw.splitlines():
        tag = line.strip()
        if SEMVER_TAG_RE.match(tag):
            return tag
    return ""


def tag_date(cwd: pathlib.Path, tag: str) -> str:
    if not tag:
        return ""
    out = git_output(["log", "-1", "--format=%cs", tag], cwd)
    return out.splitlines()[0].strip() if out else ""


def read_notes(path: pathlib.Path) -> dict[str, list[str]]:
    """The bullets under each known heading. A heading nobody would see published is an error, and so are empty notes."""
    sections: dict[str, list[str]] = {key: [] for key in HEADINGS.values()}
    current = ""
    for line in path.read_text(encoding="utf-8").splitlines():
        if line.startswith("## "):
            heading = line[3:].strip()
            if heading not in HEADINGS:
                raise SystemExit(f"{path.name}: unknown heading {heading!r}; use {', '.join(HEADINGS)}")
            current = HEADINGS[heading]
        elif line.startswith("- ") and current:
            sections[current].append(line[2:].strip())
        elif line.startswith("  ") and current and sections[current]:
            sections[current][-1] += " " + line.strip()
    if not any(sections.values()):
        raise SystemExit(f"{path.name} has no notes")
    return sections


def render_notes_md(
    version: str,
    date_str: str,
    since_tag: str,
    sections: dict[str, list[str]],
    compare_url: str,
) -> str:
    lines = [f"## Tau Omega {version} ({date_str})", ""]
    lines.append(f"What this Experimental build has{f' beyond Stable {since_tag}' if since_tag else ''}.")
    lines.append("")
    for heading, key in HEADINGS.items():
        if sections[key]:
            lines += [f"### {heading}", *(f"- {item}" for item in sections[key]), ""]
    if compare_url:
        lines += [f"Every change: {compare_url}", ""]
    return "\n".join(lines)


def strip_markdown_inline(text: str) -> str:
    text = re.sub(r"\[([^\]]+)\]\([^)]+\)", r"\1", text)
    text = text.replace("**", "").replace("__", "").replace("`", "")
    return " ".join(text.split())


def extract_summary_from_doc(path: pathlib.Path) -> str:
    paras: list[str] = []
    cur: list[str] = []
    for line in path.read_text(encoding="utf-8").splitlines():
        s = line.strip()
        if s.startswith("#"):
            if cur:
                break
            continue
        if not s:
            if cur:
                paras.append(" ".join(cur))
                break
            continue
        if s.startswith(("- ", "* ")):
            break
        cur.append(s)
    if cur and not paras:
        paras.append(" ".join(cur))
    summary = strip_markdown_inline(paras[0]) if paras else ""
    if len(summary) > 260:
        summary = summary[:257].rstrip() + "..."
    return summary


def collect_stable_entries(cwd: pathlib.Path, docs_dir: pathlib.Path, repo: str) -> list[dict]:
    if not docs_dir.is_dir():
        return []
    found: list[tuple[tuple[int, int, int], dict]] = []
    for p in docs_dir.iterdir():
        m = RELEASE_FILE_RE.match(p.name)
        if not m:
            continue
        ver = m.group(1)
        tag = f"v{ver}"
        parts = tuple(int(x) for x in ver.split("."))
        found.append(
            (
                parts,
                {
                    "version": tag,
                    "date": tag_date(cwd, tag),
                    "summary": extract_summary_from_doc(p),
                    "url": f"https://github.com/{repo}/releases/tag/{tag}",
                },
            )
        )
    found.sort(key=lambda item: item[0], reverse=True)
    return [entry for _, entry in found]


def main() -> None:
    parser = argparse.ArgumentParser(description="Generate Experimental notes and changelog.json")
    parser.add_argument("--version", required=True, help="Experimental version string (e.g. 0.9.0-experimental.42)")
    parser.add_argument("--repo", required=True, help="GitHub owner/repo (e.g. alfatreze/Tau-Omega)")
    parser.add_argument("--notes-out", required=True, type=pathlib.Path, help="Output Markdown release notes path")
    parser.add_argument("--changelog-out", required=True, type=pathlib.Path, help="Output changelog.json path")
    parser.add_argument("--docs-dir", type=pathlib.Path, default=None, help="Docs folder holding RELEASE_NOTES_*.md")
    parser.add_argument("--since-tag", default="", help="Override base Stable tag instead of auto-detecting")
    parser.add_argument("--date", default="", help="Override UTC date YYYY-MM-DD")
    args = parser.parse_args()

    cwd = pathlib.Path(__file__).resolve().parent.parent
    docs_dir = args.docs_dir or (cwd / "docs")
    date_str = args.date or datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%d")

    since_tag = args.since_tag or latest_stable_tag(cwd)
    sections = read_notes(docs_dir / "EXPERIMENTAL_NOTES.md")
    compare_url = (
        f"https://github.com/{args.repo}/compare/{since_tag}...experimental-channel"
        if since_tag
        else f"https://github.com/{args.repo}/commits/main"
    )

    notes_md = render_notes_md(args.version, date_str, since_tag, sections, compare_url)
    args.notes_out.parent.mkdir(parents=True, exist_ok=True)
    args.notes_out.write_text(notes_md, encoding="utf-8")

    changelog = {
        "schema_version": 1,
        "releases_url": f"https://github.com/{args.repo}/releases",
        "experimental": {
            "version": args.version,
            "date": date_str,
            "since_stable": since_tag,
            "compare_url": compare_url,
            "sections": {k: [strip_markdown_inline(i) for i in v] for k, v in sections.items()},
        },
        "stable": collect_stable_entries(cwd, docs_dir, args.repo),
    }
    args.changelog_out.parent.mkdir(parents=True, exist_ok=True)
    args.changelog_out.write_text(json.dumps(changelog, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
