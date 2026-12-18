#!/usr/bin/env python3
"""Read-only hygiene check for the F14 release/security consolidation docs.

Checks, per document:
  - no scratch absolute paths (scratch temp/home roots are not allowed in tracked docs);
  - no obvious secret/PII patterns (patterns only, never real values);
  - every relative markdown link resolves to an existing path inside the repo;
  - every `path:line` / `path:start-end` citation resolves to a repo text file and an
    in-range line span (never reads secret-bearing config files);
  - basic structural markers (non-claims + operator/dossier context present).

Standard library only, no network, no writes, no builds, no secret/config reads.
Usage: python3 scripts/security/check-security-docs.py [--files <doc> ...]
Exit 0 only when every check passes.
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
DEFAULT_FILES = [
    "docs/rowser/SECURITY-2FA-STEPUP.md",
    "docs/rowser/RELEASE-SECURITY-STATUS.md",
]

# Path components that must never be read by this check even if cited in a document.
FORBIDDEN_READ_NAMES = {".env", "service.json", "opencode.json", "hosts.yml", "relay-pairing.json", "config.json"}

SCRATCH_PATH = re.compile(r"(?<![A-Za-z0-9_.-])(?:/tmp|/var/tmp|/root)(?:/|\b)")

SECRET_PATTERNS = [
    ("private key block", re.compile(r"-----BEGIN [A-Z ]*PRIVATE KEY-----")),
    ("GitHub token", re.compile(r"\b(?:ghp|gho|ghu|ghs|ghr)_[A-Za-z0-9]{20,}")),
    ("GitHub fine-grained token", re.compile(r"\bgithub_pat_[A-Za-z0-9_]{20,}")),
    ("AWS access key", re.compile(r"\bAKIA[0-9A-Z]{16}\b")),
    ("npm token", re.compile(r"\bnpm_[A-Za-z0-9]{20,}")),
    ("OpenAI-style key", re.compile(r"\bsk-[A-Za-z0-9_-]{20,}")),
    ("token-like 43-char value", re.compile(r"(?<![A-Za-z0-9_-])[A-Za-z0-9_-]{43}(?![A-Za-z0-9_-])")),
    ("email address", re.compile(r"\b[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}\b")),
    ("bearer value", re.compile(r"Authorization:\s*Bearer\s+[A-Za-z0-9._~+/=-]{16,}", re.IGNORECASE)),
]

LINK = re.compile(r"\[[^\]]*\]\(([^)\s]+)(?:\s+\"[^\"]*\")?\)")
CITATION = re.compile(r"(?<![A-Za-z0-9_./:-])([A-Za-z0-9_./-]+):(\d+)(?:-(\d+))?")


def is_secret_like(path: Path) -> bool:
    name = path.name.lower()
    return name in FORBIDDEN_READ_NAMES or name.startswith(".env.")


def resolve_citation_path(token: str, doc_dir: Path) -> Path | None:
    """Resolve a cited path relative to the repo root or the document directory."""
    cleaned = token.removeprefix("./")
    if not cleaned or cleaned.startswith("/") or ".." in cleaned.split("/"):
        return None
    candidates = [ROOT / cleaned, doc_dir / cleaned]
    for candidate in candidates:
        try:
            resolved = candidate.resolve()
        except OSError:
            continue
        if resolved.is_file():
            return resolved
    return None


def line_count(path: Path) -> int:
    with path.open("r", encoding="utf-8", errors="replace") as handle:
        return sum(1 for _ in handle)


def check_doc(rel: str, errors: list[str]) -> tuple[int, int]:
    doc_path = (ROOT / rel).resolve()
    if not doc_path.is_file():
        errors.append(f"{rel}: missing file")
        return 0, 0
    try:
        text = doc_path.read_text(encoding="utf-8")
    except OSError as exc:
        errors.append(f"{rel}: cannot read: {exc}")
        return 0, 0
    if not text.strip():
        errors.append(f"{rel}: empty document")
        return 0, 0
    doc_dir = doc_path.parent

    for pattern, label in [
        (SCRATCH_PATH, "scratch absolute path"),
        *[(rx, label) for label, rx in SECRET_PATTERNS],
    ]:
        for match in pattern.finditer(text):
            line_no = text.count("\n", 0, match.start()) + 1
            errors.append(f"{rel}:{line_no}: forbidden {label} pattern")

    links = 0
    for match in LINK.finditer(text):
        target = match.group(1).strip()
        line_no = text.count("\n", 0, match.start()) + 1
        if target.startswith(("http://", "https://", "mailto:", "#")):
            continue
        clean = target.split("#", 1)[0].split("?", 1)[0]
        if not clean:
            continue
        if clean.startswith("/"):
            errors.append(f"{rel}:{line_no}: link must be relative, got {target!r}")
            continue
        links += 1
        resolved = (doc_dir / clean).resolve()
        try:
            resolved.relative_to(ROOT)
        except ValueError:
            errors.append(f"{rel}:{line_no}: link escapes repo: {target!r}")
            continue
        if not resolved.exists():
            errors.append(f"{rel}:{line_no}: broken relative link: {target!r}")

    citations = 0
    cache: dict[Path, int] = {}
    for match in CITATION.finditer(text):
        token, start_s, end_s = match.group(1), match.group(2), match.group(3)
        line_no = text.count("\n", 0, match.start()) + 1
        if token.startswith(("http", "https", "ws", "wss", "vault")) or token.endswith("://"):
            continue
        if token.startswith(("localhost", "127.", "0.0.0.0", "::1")):
            continue
        resolved = resolve_citation_path(token, doc_dir)
        if resolved is None:
            # Only treat likely repo citations as errors (path has a slash or a known root file).
            if "/" in token or token in {"install", "RELEASING.md", "install.ps1"}:
                errors.append(f"{rel}:{line_no}: cited path not found: {token}")
            continue
        try:
            resolved.relative_to(ROOT)
        except ValueError:
            errors.append(f"{rel}:{line_no}: cited path escapes repo: {token}")
            continue
        if is_secret_like(resolved):
            errors.append(f"{rel}:{line_no}: refusing to read secret-bearing config cited as {token}")
            continue
        citations += 1
        if resolved not in cache:
            try:
                cache[resolved] = line_count(resolved)
            except OSError:
                errors.append(f"{rel}:{line_no}: cited file unreadable: {token}")
                continue
        total = cache[resolved]
        start = int(start_s)
        end = int(end_s) if end_s else start
        if end < start:
            errors.append(f"{rel}:{line_no}: citation range reversed: {token}:{start_s}-{end_s}")
        elif start < 1 or end > total:
            errors.append(f"{rel}:{line_no}: citation out of range: {token}:{start_s}-{end_s} (file has {total} lines)")

    lowered = text.lower()
    for needle in ("non-claim", "operator", "dossier"):
        if needle not in lowered:
            errors.append(f"{rel}: missing expected marker {needle!r}")
    return links, citations


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--files", nargs="+", default=DEFAULT_FILES, help="repo-relative markdown files to check")
    args = parser.parse_args(argv)

    errors: list[str] = []
    total_links = total_citations = 0
    for rel in args.files:
        links, citations = check_doc(rel, errors)
        total_links += links
        total_citations += citations
        if not any(error.startswith(f"{rel}:") for error in errors):
            print(f"ok {rel}: {links} relative links, {citations} path:line citations")

    if errors:
        for error in errors:
            print(f"error: {error}", file=sys.stderr)
        print(f"FAILED: {len(errors)} problem(s)", file=sys.stderr)
        return 1
    print(f"OK: {len(args.files)} document(s), {total_links} links, {total_citations} citations")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
