#!/usr/bin/env python3
"""Isolated /ui/ static-shell smoke test for the Rowser relay.

Local mode (default, isolated):
  * takes --bin <rowser binary> (default: env ROWSER_BIN; missing is refused);
  * creates a temp root under /tmp/opencode/f13-e5-smoke-* with isolated
    OPENCODE_BROWSER_HOME, HOME and XDG dirs, and a minimal child environment
    (no inherited env, no service.json / secret config read; update/autostart off);
  * picks a free loopback port, refusing 19988 and any port held by the live
    relay pid 558;
  * launches `<bin> serve` in its own session/process group, waits for /version
    200 (pid must be the spawned process), then asserts the /ui/ HTTP contract
    (exact headers/CSP/cache/ETag/304, HEAD, assets, JSON 404 misses, Bearer and
    Host/Fetch-Site gates, existing routes) and the no-data-bearing shell rules;
  * stops its own process group with SIGTERM and asserts pid 558 alive
    before/after, port closed, no leftover child/zombie, Chrome unchanged, and
    the temp root contains only the expected relay files (token never read;
    mode/size only).

Public/staging mode (--url <base>):
  * read-only GET/HEAD checks without a token, cookie or Authorization header;
  * refuses non-http(s), URLs with userinfo/query/fragment/path, and port 19988;
  * TLS certificate verification is on (no bypass) and redirects are not followed.
  This mode is for a later operator-approved smoke only: C13 (hostname/auth/
  tenancy/remote) and OP-11 (Railway cost/mutation) must be decided first.
  * --edge-no-transform (only with --url): accept exactly the recorded Railway
    edge strings `no-cache, no-transform` (index) and
    `public, max-age=31536000, immutable, no-transform` (assets); every other
    check is unchanged and default --url mode stays strict.
  * --allow-panel-root-303 (only with --url): the `/` probe additionally passes
    on 303 -> */login with no version JSON (shared panel root); all other
    probes still require 4xx.

--self-test: no network and no binary; pure-helper cases only (strict rejects
edge strings, edge accepts only the exact strings above, panel-root predicate).

Writes a JSON result (checks + observed statuses/headers) and a pass/fail
summary to --out. Exits 0 only when every check passes. Python stdlib only.
"""

from __future__ import annotations

import argparse
import datetime
import errno
import hashlib
import json
import os
import re
import signal
import socket
import ssl
import stat
import subprocess
import sys
import tempfile
import time
import urllib.parse
from pathlib import Path

CSP = (
    "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' blob:; "
    "connect-src 'self' ws://127.0.0.1:*; font-src 'none'; object-src 'none'; "
    "base-uri 'none'; form-action 'none'; frame-ancestors 'none'"
)
LIVE_PORT = 19988
LIVE_PID = 558
INDEX_CACHE = "no-cache"
ASSET_CACHE = "public, max-age=31536000, immutable"
# Recorded temporary-Railway-edge strings (Hikari otherwise gzips/weakens ETag/adds Vary).
# Accepted only under explicit --edge-no-transform in --url mode; local stays strict.
INDEX_CACHE_EDGE = "no-cache, no-transform"
ASSET_CACHE_EDGE = "public, max-age=31536000, immutable, no-transform"
TMP_BASE = "/tmp/opencode"

MIME = {
    "html": "text/html; charset=utf-8",
    "js": "text/javascript; charset=utf-8",
    "css": "text/css; charset=utf-8",
    "png": "image/png",
    "svg": "image/svg+xml",
    "json": "application/json",
    "webmanifest": "application/manifest+json",
}

REQUIRED_COPY = [
    "Pilot 0.0.1 · in evolution · not a general release",
    "Skip to content",
    "Static preview shell — no live data, no actions, and no bearer token in this page. Data access is an open operator gate (Q2/OP-5).",
    "Nothing waiting for you.",
    "Live handoff data is not connected in this static shell.",
    "Example only — static, not live",
    "Preview — 2FA approval card (static example)",
    "Blind fill result: [hidden: N characters]",
    "Only fictional vault://browser/example/* refs are shown.",
    "vault://browser/example/totp",
    "vault://browser/example/login",
    "vault://browser/example/card",
    "vault://browser/example/otp",
    "Rowser pilot 0.0.1 — in evolution, under operator validation. Not a general release.",
    "No live data, actions, bearer token, storage, cookies or service worker.",
    "This UI shell is loopback-only; remote UI access and mobile install are not shipped (C13 open).",
    "No CAPTCHA solver; a human resolves challenges.",
]

FORBIDDEN_TEXT_STRINGS = [
    "//content",
    "64 slots",
    "0 Flares",
    "65%",
    "0m42s",
    "Pack ready",
    "Session ID",
    "sw-",
    "github/totp_secret",
    "8 of 12",
    "Hunt 2",
    "Hunt 3",
    "4 Raptors",
    "expires in 4 min",
    "Swarm kernel",
]
FORBIDDEN_TEXT_PATTERNS = [
    (r"\b\d+\s*(?:min|s|ms)\b", "timer-like literal"),
    (r"\bOnline\b", "Online state"),
    (r"\bReady\b", "Ready state"),
    (r"\bConnected\b", "Connected state"),
    (r"\bStarted\b", "Started state"),
    (r"\bUpdated\b", "Updated state"),
    (r"\d+\s*%", "percentage metric"),
    (r"\b\d+\s+Raptors\b", "Raptor count"),
    (r"\b\d+\s+of\s+\d+\s+targets\b", "target count"),
    (r"\bGA\b", "GA claim"),
]
FORBIDDEN_JS = [
    "fetch",
    "XMLHttpRequest",
    "WebSocket",
    "EventSource",
    "sendBeacon",
    "localStorage",
    "sessionStorage",
    "indexedDB",
    "caches",
    "serviceWorker",
    "document.cookie",
    "navigator.clipboard",
    "Bearer",
    "Authorization",
    "rstr1",
    "jti",
    "innerHTML",
    "outerHTML",
    "insertAdjacentHTML",
    "document.write",
    "eval",
    "Function(",
    "setTimeout",
    "setInterval",
    "requestAnimationFrame",
    "Date.now",
    "new Date",
    "pushState",
    "replaceState",
    "location.assign",
    "location.replace",
]
FORBIDDEN_CSS = [
    "linear-gradient",
    "radial-gradient",
    "@keyframes",
    "filter: blur",
    "@font-face",
    "url(http",
    "@import",
]
FORBIDDEN_TOKEN_STRINGS = [
    "Bearer",
    "Authorization",
    "rstr1",
    "jti",
    "relay-token",
    "service.json",
    "Set-Cookie",
]
FORBIDDEN_TAGS = [
    "<form",
    "<input",
    "<textarea",
    "<select",
    "<iframe",
    "<object",
    "<embed",
    "<progress",
    "<meter",
    "<base",
]


class GuardError(RuntimeError):
    """Fail-closed refusal before any relay/browser work."""


class HttpResult:
    def __init__(self, status: int, headers: list[tuple[str, str]], body: bytes):
        self.status = status
        self.headers = headers
        self.body = body

    def get(self, name: str, default=None):
        lowered = name.lower()
        for key, value in self.headers:
            if key.lower() == lowered:
                return value
        return default

    def all(self, name: str) -> list[str]:
        lowered = name.lower()
        return [value for key, value in self.headers if key.lower() == lowered]

    def json(self):
        return json.loads(self.body.decode("utf-8"))


class Recorder:
    def __init__(self) -> None:
        self.checks: list[dict] = []

    def check(self, name: str, ok: bool, detail: str = "") -> bool:
        ok = bool(ok)
        if not ok:
            detail = str(detail).replace("\n", " ")[:300]
        self.checks.append({"name": name, "ok": ok, "detail": "" if ok else detail})
        print(("PASS " if ok else "FAIL ") + name + (f" :: {detail}" if not ok and detail else ""))
        return ok

    @property
    def failed(self) -> list[dict]:
        return [item for item in self.checks if not item["ok"]]

    def summary(self) -> dict:
        total = len(self.checks)
        failed = len(self.failed)
        return {"total": total, "passed": total - failed, "failed": failed}


def expected_caches(edge_no_transform: bool) -> tuple[str, str]:
    """(index, asset) Cache-Control strings expected for this run (exact match only)."""
    if edge_no_transform:
        return INDEX_CACHE_EDGE, ASSET_CACHE_EDGE
    return INDEX_CACHE, ASSET_CACHE


def cache_matches(actual: str | None, expected: str) -> bool:
    """Exact string equality: reordered/extra/bare directives never pass."""
    return actual == expected


def public_probe_denied(
    status: int,
    location: str | None,
    body: bytes,
    allow_panel_root_303: bool,
) -> bool:
    """Denied-probe predicate for public mode.

    Passes on any 4xx with no version JSON. Only when allow_panel_root_303 is
    set (callers may set it solely for path `/`), a 303 whose Location ends
    `/login` with no version JSON also passes. 200/other 3xx never pass.
    """
    if b'"extensionProtocol"' in body or b'"version"' in body:
        return False
    if 400 <= status < 500:
        return True
    if allow_panel_root_303 and status == 303 and location is not None and location.endswith("/login"):
        return True
    return False


def check_flag_combination(url_present: bool, edge_no_transform: bool, allow_panel_root_303: bool) -> None:
    """--edge-no-transform / --allow-panel-root-303 are valid only with --url."""
    if (edge_no_transform or allow_panel_root_303) and not url_present:
        raise GuardError("--edge-no-transform and --allow-panel-root-303 are valid only with --url")


def sha256_file(path: str) -> str:
    digest = hashlib.sha256()
    with open(path, "rb") as handle:
        for chunk in iter(lambda: handle.read(1 << 20), b""):
            digest.update(chunk)
    return digest.hexdigest()


def proc_stat_fields(pid: int):
    try:
        raw = Path(f"/proc/{pid}/stat").read_text()
    except OSError:
        return None
    end = raw.rfind(")")
    if end < 0:
        return None
    rest = raw[end + 2 :].split()
    if len(rest) < 3:
        return None
    try:
        return rest[0], int(rest[1]), int(rest[2])
    except ValueError:
        return None


def pid_info(pid: int):
    fields = proc_stat_fields(pid)
    if not fields:
        return None
    state, ppid, pgrp = fields
    return {"state": state, "ppid": ppid, "pgrp": pgrp}


def pid_alive(pid: int) -> bool:
    info = pid_info(pid)
    return bool(info) and info["state"] not in ("Z", "X")


def all_pids() -> list[int]:
    pids = []
    try:
        for entry in os.listdir("/proc"):
            if entry.isdigit():
                pids.append(int(entry))
    except OSError:
        pass
    return sorted(pids)


def zombie_pids() -> list[int]:
    return [pid for pid in all_pids() if (proc_stat_fields(pid) or ("",))[0] == "Z"]


def children_of(pid: int) -> list[int]:
    result = []
    for other in all_pids():
        fields = proc_stat_fields(other)
        if fields and fields[1] == pid:
            result.append(other)
    return result


def group_pids(pgid: int) -> list[int]:
    result = []
    for other in all_pids():
        fields = proc_stat_fields(other)
        if fields and fields[2] == pgid:
            result.append(other)
    return result


def pid_listening_ports(pid: int) -> set[int]:
    inodes: set[str] = set()
    fd_dir = Path(f"/proc/{pid}/fd")
    try:
        for entry in fd_dir.iterdir():
            try:
                target = os.readlink(entry)
            except OSError:
                continue
            if target.startswith("socket:[") and target.endswith("]"):
                inodes.add(target[8:-1])
    except OSError:
        return set()
    ports: set[int] = set()
    for table in ("/proc/net/tcp", "/proc/net/tcp6"):
        try:
            lines = Path(table).read_text().splitlines()[1:]
        except OSError:
            continue
        for line in lines:
            parts = line.split()
            if len(parts) < 10 or parts[3] != "0A":
                continue
            if parts[9] not in inodes:
                continue
            try:
                local_port = int(parts[1].rsplit(":", 1)[1], 16)
            except (ValueError, IndexError):
                continue
            ports.add(local_port)
    return ports


def chrome_pids() -> list[int]:
    found = []
    for pid in all_pids():
        try:
            raw = Path(f"/proc/{pid}/cmdline").read_bytes()
        except OSError:
            continue
        if not raw:
            continue
        exe = raw.split(b"\0", 1)[0].decode("utf-8", "replace")
        name = os.path.basename(exe).lower()
        if "chrom" in name or name in ("google-chrome", "chromium", "chromium-browser", "helium", "headless_shell"):
            found.append(pid)
    return found


def tree_entries(root: str) -> list[dict]:
    entries = []
    for dirpath, dirnames, filenames in os.walk(root):
        dirnames.sort()
        filenames.sort()
        for name in [*dirnames, *filenames]:
            full = os.path.join(dirpath, name)
            rel = os.path.relpath(full, root)
            st = os.lstat(full)
            kind = "dir" if stat.S_ISDIR(st.st_mode) else ("file" if stat.S_ISREG(st.st_mode) else "other")
            entries.append(
                {
                    "path": rel,
                    "kind": kind,
                    "mode": oct(stat.S_IMODE(st.st_mode)),
                    "size": st.st_size,
                }
            )
    return sorted(entries, key=lambda item: item["path"])


def decode_chunked(body: bytes) -> bytes:
    out = bytearray()
    rest = body
    while rest:
        line, sep, tail = rest.partition(b"\r\n")
        if not sep:
            raise ValueError("truncated chunked body")
        size_text = line.split(b";", 1)[0].strip()
        size = int(size_text, 16)
        if size == 0:
            break
        if len(tail) < size + 2:
            raise ValueError("short chunked body")
        out += tail[:size]
        rest = tail[size + 2 :]
    return bytes(out)


def raw_http(
    host: str,
    port: int,
    method: str,
    path: str,
    headers: list[tuple[str, str]],
    body: bytes | None = None,
    use_tls: bool = False,
    timeout: float = 10.0,
) -> HttpResult:
    """One raw HTTP/1.1 request. Caller owns every header (Host included)."""
    sock = socket.create_connection((host, port), timeout=timeout)
    try:
        if use_tls:
            context = ssl.create_default_context()
            sock = context.wrap_socket(sock, server_hostname=host)
        head_lines = [f"{method} {path} HTTP/1.1"]
        for name, value in headers:
            head_lines.append(f"{name}: {value}")
        if body is not None:
            head_lines.append(f"Content-Length: {len(body)}")
        request = ("\r\n".join(head_lines) + "\r\n\r\n").encode("latin-1")
        if body:
            request += body
        sock.sendall(request)
        chunks = []
        while True:
            try:
                data = sock.recv(65536)
            except socket.timeout as exc:
                raise RuntimeError(f"timeout reading {method} {path}") from exc
            if not data:
                break
            chunks.append(data)
    finally:
        try:
            sock.close()
        except OSError:
            pass
    raw = b"".join(chunks)
    head, sep, rest = raw.partition(b"\r\n\r\n")
    if not sep:
        raise RuntimeError(f"incomplete HTTP response for {method} {path}: {raw[:80]!r}")
    lines = head.decode("latin-1").split("\r\n")
    try:
        status = int(lines[0].split()[1])
    except (IndexError, ValueError) as exc:
        raise RuntimeError(f"bad status line for {method} {path}: {lines[0]!r}") from exc
    parsed_headers: list[tuple[str, str]] = []
    for line in lines[1:]:
        if ":" not in line:
            continue
        name, value = line.split(":", 1)
        parsed_headers.append((name.strip(), value.strip()))
    te = next((v for k, v in parsed_headers if k.lower() == "transfer-encoding"), "")
    if "chunked" in te.lower():
        rest = decode_chunked(rest)
    return HttpResult(status, parsed_headers, rest)


def pick_free_port(live_ports: set[int], explicit: int | None = None) -> int:
    def acceptable(port: int) -> bool:
        if port <= 0 or port > 65535 or port == LIVE_PORT or port in live_ports:
            return False
        probe = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        try:
            probe.settimeout(0.5)
            return probe.connect_ex(("127.0.0.1", port)) != 0
        finally:
            probe.close()

    if explicit is not None:
        if explicit == LIVE_PORT:
            raise GuardError("refusing port 19988 (live relay)")
        if explicit in live_ports:
            raise GuardError(f"refusing port {explicit}: held by pid {LIVE_PID}")
        if not acceptable(explicit):
            raise GuardError(f"port {explicit} is not free on 127.0.0.1")
        return explicit
    for _ in range(40):
        probe = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        try:
            probe.bind(("127.0.0.1", 0))
            port = probe.getsockname()[1]
        finally:
            probe.close()
        if acceptable(port):
            return port
    raise GuardError("could not find a free loopback port")


def port_closed(port: int) -> bool:
    probe = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    try:
        probe.settimeout(0.5)
        return probe.connect_ex(("127.0.0.1", port)) != 0
    finally:
        probe.close()


def strip_tags_text(html: str) -> str:
    return re.sub(r"\s+", " ", re.sub(r"<[^>]*>", " ", html)).strip()


def safe_visible(headers: HttpResult) -> dict:
    keys = [
        "content-type",
        "cache-control",
        "content-length",
        "etag",
        "location",
        "content-security-policy",
        "x-content-type-options",
        "referrer-policy",
        "set-cookie",
        "content-encoding",
        "vary",
    ]
    return {key: headers.get(key) for key in keys if headers.get(key) is not None}


def run_ui_contract(
    rec: Recorder,
    request,
    mode: str,
    observed: dict,
    index_cache: str = INDEX_CACHE,
    asset_cache: str = ASSET_CACHE,
) -> None:
    """Shared /ui/ contract (local strict by default; public may opt into edge strings)."""
    prefix = f"{mode}:"

    def check(name: str, ok: bool, detail: str = "") -> bool:
        return rec.check(f"{prefix} {name}", ok, detail)

    def ui_headers(resp: HttpResult, ctx: str) -> None:
        check(f"{ctx}: CSP exact", resp.get("content-security-policy") == CSP, repr(resp.get("content-security-policy")))
        check(f"{ctx}: nosniff", resp.get("x-content-type-options") == "nosniff", repr(resp.get("x-content-type-options")))
        check(f"{ctx}: no-referrer", resp.get("referrer-policy") == "no-referrer", repr(resp.get("referrer-policy")))
        check(f"{ctx}: no Set-Cookie", resp.get("set-cookie") is None, repr(resp.get("set-cookie")))
        check(f"{ctx}: no Content-Encoding", resp.get("content-encoding") is None, repr(resp.get("content-encoding")))
        check(f"{ctx}: no Vary", resp.get("vary") is None, repr(resp.get("vary")))

    # /ui -> /ui/ (GET + HEAD)
    redirect = request("GET", "/ui", [])
    check("/ui 308", redirect.status == 308, str(redirect.status))
    check("/ui Location /ui/", redirect.get("location") == "/ui/", repr(redirect.get("location")))
    check("/ui empty body", redirect.body == b"", repr(redirect.body[:60]))
    ui_headers(redirect, "/ui")
    head_redirect = request("HEAD", "/ui", [])
    check("HEAD /ui 308 empty", head_redirect.status == 308 and head_redirect.body == b"" and head_redirect.get("location") == "/ui/", f"{head_redirect.status} {head_redirect.get('location')!r}")
    ui_headers(head_redirect, "HEAD /ui")

    # /ui/ index
    index = request("GET", "/ui/", [("Accept-Encoding", "gzip")])
    check("/ui/ 200", index.status == 200, str(index.status))
    check("/ui/ content-type", index.get("content-type") == "text/html; charset=utf-8", repr(index.get("content-type")))
    check("/ui/ cache-control no-cache", cache_matches(index.get("cache-control"), index_cache), repr(index.get("cache-control")))
    etag = index.get("etag", "")
    check("/ui/ strong quoted 64-hex ETag", bool(re.fullmatch(r'"[0-9a-f]{64}"', etag or "")), repr(etag))
    check("/ui/ Content-Length matches body", index.get("content-length") == str(len(index.body)), f"{index.get('content-length')} vs {len(index.body)}")
    check("/ui/ body starts <!doctype html>", index.body[:15].lower() == b"<!doctype html>", repr(index.body[:40]))
    check("/ui/ built shell (not fallback)", b'data-ui-fallback="1"' not in index.body, "fallback marker present")
    check("/ui/ ETag sha256(body)", etag == '"' + hashlib.sha256(index.body).hexdigest() + '"', f"{etag} vs sha256")
    ui_headers(index, "/ui/")
    index_etag = etag
    index_bytes = index.body
    index_sha = hashlib.sha256(index_bytes).hexdigest()
    observed["ui_index"] = {
        "status": index.status,
        "content_type": index.get("content-type"),
        "cache_control": index.get("cache-control"),
        "etag": etag,
        "content_length": len(index_bytes),
        "sha256": index_sha,
        "headers": safe_visible(index),
    }

    # /ui/index.html exact match
    named = request("GET", "/ui/index.html", [])
    check("/ui/index.html 200 same bytes/etag", named.status == 200 and named.body == index_bytes and named.get("etag") == index_etag and cache_matches(named.get("cache-control"), index_cache), f"{named.status} {named.get('etag')}")
    check("/ui/index.html content-type", named.get("content-type") == "text/html; charset=utf-8", repr(named.get("content-type")))
    ui_headers(named, "/ui/index.html")

    # HEAD parity
    head = request("HEAD", "/ui/", [])
    check("HEAD /ui/ 200 empty body", head.status == 200 and head.body == b"", f"{head.status} {len(head.body)}")
    check("HEAD /ui/ Content-Length == GET body len", head.get("content-length") == str(len(index_bytes)), repr(head.get("content-length")))
    for name in [
        "content-type",
        "cache-control",
        "etag",
        "content-security-policy",
        "x-content-type-options",
        "referrer-policy",
    ]:
        check(f"HEAD /ui/ header {name} matches GET", head.get(name) == index.get(name), f"{head.get(name)!r} vs {index.get(name)!r}")
    ui_headers(head, "HEAD /ui/")
    head_named = request("HEAD", "/ui/index.html", [])
    check("HEAD /ui/index.html 200 empty same ETag", head_named.status == 200 and head_named.body == b"" and head_named.get("etag") == index_etag, f"{head_named.status} {head_named.get('etag')}")
    ui_headers(head_named, "HEAD /ui/index.html")

    # If-None-Match revalidation on /ui/
    for label, value in [
        ("exact", index_etag),
        ("weak", "W/" + index_etag),
        ("star", "*"),
        ("comma-list", '"junk", ' + index_etag),
    ]:
        resp = request("GET", "/ui/", [("If-None-Match", value)])
        check(f"/ui/ 304 ({label})", resp.status == 304 and resp.body == b"" and resp.get("etag") == index_etag and cache_matches(resp.get("cache-control"), index_cache) and resp.get("content-length") is None, f"{resp.status} {len(resp.body)} {resp.get('etag')!r}")
        ui_headers(resp, f"/ui/ 304 ({label})")
    dup = request("GET", "/ui/", [("If-None-Match", '"junk"'), ("If-None-Match", index_etag)])
    check("/ui/ 304 (duplicate header lines)", dup.status == 304 and dup.body == b"" and dup.get("etag") == index_etag, f"{dup.status} {len(dup.body)}")
    ui_headers(dup, "/ui/ 304 (duplicate lines)")
    stale = request("GET", "/ui/", [("If-None-Match", '"stale"')])
    check("/ui/ stale If-None-Match -> 200 full body", stale.status == 200 and stale.body == index_bytes and stale.get("etag") == index_etag, f"{stale.status} {len(stale.body)}")
    ui_headers(stale, "/ui/ stale")

    # Assets referenced by the served index
    asset_paths = sorted({m.decode("ascii") for m in re.findall(rb"/ui/assets/[A-Za-z0-9._/-]+", index_bytes)})
    check("index references /ui/assets/* (>= 2)", len(asset_paths) >= 2, repr(asset_paths))
    observed["ui_assets"] = []
    js_paths = []
    css_texts = []
    js_texts = []
    for path in asset_paths:
        extension = path.rsplit(".", 1)[-1].lower() if "." in path.rsplit("/", 1)[-1] else ""
        expected_mime = MIME.get(extension)
        resp = request("GET", path, [("Accept-Encoding", "gzip")])
        asset_etag = resp.get("etag", "")
        check(f"asset {path} 200", resp.status == 200, str(resp.status))
        check(f"asset {path} MIME", expected_mime is not None and resp.get("content-type") == expected_mime, f"{resp.get('content-type')!r} expected {expected_mime!r}")
        check(f"asset {path} immutable", cache_matches(resp.get("cache-control"), asset_cache), repr(resp.get("cache-control")))
        check(f"asset {path} strong 64-hex ETag", bool(re.fullmatch(r'"[0-9a-f]{64}"', asset_etag or "")), repr(asset_etag))
        check(f"asset {path} ETag sha256(body)", asset_etag == '"' + hashlib.sha256(resp.body).hexdigest() + '"', repr(asset_etag))
        check(f"asset {path} Content-Length", resp.get("content-length") == str(len(resp.body)), f"{resp.get('content-length')} vs {len(resp.body)}")
        check(f"asset {path} non-empty", len(resp.body) > 0, "empty asset")
        ui_headers(resp, f"asset {path}")
        observed["ui_assets"].append(
            {
                "path": path,
                "status": resp.status,
                "content_type": resp.get("content-type"),
                "cache_control": resp.get("cache-control"),
                "etag": asset_etag,
                "content_length": len(resp.body),
            }
        )
        if extension == "js":
            js_paths.append(path)
            js_texts.append(resp.body.decode("utf-8", "replace"))
        elif extension == "css":
            css_texts.append(resp.body.decode("utf-8", "replace"))

        head_asset = request("HEAD", path, [])
        check(f"asset {path} HEAD 200 empty same CL/ETag", head_asset.status == 200 and head_asset.body == b"" and head_asset.get("content-length") == str(len(resp.body)) and head_asset.get("etag") == asset_etag, f"{head_asset.status} {head_asset.get('content-length')!r} {head_asset.get('etag')!r}")
        check(f"asset {path} HEAD cache/type match GET", cache_matches(head_asset.get("cache-control"), asset_cache) and head_asset.get("content-type") == resp.get("content-type"), f"{head_asset.get('cache-control')!r} {head_asset.get('content-type')!r}")
        ui_headers(head_asset, f"HEAD asset {path}")

        for label, value in [
            ("exact", asset_etag),
            ("weak", "W/" + asset_etag),
            ("star", "*"),
            ("comma-list", '"junk", ' + asset_etag),
        ]:
            cached = request("GET", path, [("If-None-Match", value)])
            check(f"asset {path} 304 ({label})", cached.status == 304 and cached.body == b"" and cached.get("etag") == asset_etag and cache_matches(cached.get("cache-control"), asset_cache) and cached.get("content-length") is None, f"{cached.status} {len(cached.body)}")
            ui_headers(cached, f"asset {path} 304 ({label})")
        stale_asset = request("GET", path, [("If-None-Match", '"stale"')])
        check(f"asset {path} stale -> 200 same body", stale_asset.status == 200 and stale_asset.body == resp.body and stale_asset.get("etag") == asset_etag, f"{stale_asset.status} {len(stale_asset.body)}")
        ui_headers(stale_asset, f"asset {path} stale")

    # Misses: JSON 404 no-store, no SPA fallback (unknown, map, ui-build.json, traversal, backslash)
    miss_paths = [
        "/ui/missing",
        "/ui/assets/nope.js",
        "/ui/assets/app.js.map",
        (js_paths[0] + ".map") if js_paths else "/ui/assets/index.js.map",
        "/ui/ui-build.json",
        "/ui/../Cargo.toml",
        "/ui/%2e%2e/Cargo.toml",
        "/ui/%2E%2E/Cargo.toml",
        "/ui/..%2fCargo.toml",
        "/ui/\\..\\Cargo.toml",
        "/ui/assets/..%2f..%2fCargo.toml",
        "/ui/index.html/",
        "/ui//index.html",
        "/ui/assets/",
        "/ui//",
    ]
    for path in miss_paths:
        resp = request("GET", path, [])
        parsed = None
        try:
            parsed = resp.json()
        except Exception:
            parsed = None
        check(
            f"miss {path} JSON 404 no-store",
            resp.status == 404
            and resp.get("content-type") == "application/json"
            and resp.get("cache-control") == "no-store"
            and parsed == {"error": "Not found", "code": "not-found"}
            and not resp.body[:1].startswith(b"<"),
            f"{resp.status} {resp.get('content-type')!r} {resp.get('cache-control')!r} {resp.body[:80]!r}",
        )
        ui_headers(resp, f"miss {path}")
    head_miss = request("HEAD", "/ui/missing", [])
    check(
        "HEAD /ui/missing 404 JSON empty",
        head_miss.status == 404 and head_miss.body == b"" and head_miss.get("content-type") == "application/json" and head_miss.get("cache-control") == "no-store",
        f"{head_miss.status} {head_miss.get('content-type')!r} {len(head_miss.body)}",
    )
    ui_headers(head_miss, "HEAD /ui/missing")
    observed["miss"] = {
        "status": 404,
        "content_type": "application/json",
        "cache_control": "no-store",
        "body": '{"error":"Not found","code":"not-found"}',
    }

    # No-data-bearing static shell assertions
    html = index_bytes.decode("utf-8", "replace")
    html_lower = html.lower()
    missing_copy = [line for line in REQUIRED_COPY if line not in html]
    check("copy: required honest empty-state/preview/vault lines", not missing_copy, repr(missing_copy))
    vault_refs = re.findall(r"vault://[^\s<>\"']+", html)
    bad_refs = [ref for ref in vault_refs if not ref.startswith("vault://browser/example/")]
    check("copy: only fictional vault://browser/example/* refs", not bad_refs and all(
        f"vault://browser/example/{name}" in html for name in ("totp", "login", "card", "otp")
    ), repr(bad_refs))
    check("copy: masked fill count only [hidden: N characters]", "[hidden: N characters]" in html, "missing masked count copy")

    buttons = re.findall(r"<button\b[^>]*>", html)
    bad_buttons = []
    for tag in buttons:
        described = re.search(r"aria-describedby=([\w-]+)", tag)
        if "type=button" not in tag or "disabled" not in tag or "aria-disabled=true" not in tag or not described:
            bad_buttons.append(tag[:120])
        elif not re.search(rf'id={re.escape(described.group(1))}>', html):
            bad_buttons.append(f"missing note for {described.group(1)}")
    check("controls: every <button> disabled/type=button/aria-disabled/described", len(buttons) >= 1 and not bad_buttons, f"{len(buttons)} buttons; bad={bad_buttons}")

    forbidden_tags = [tag for tag in FORBIDDEN_TAGS if tag in html_lower]
    check("markup: no forms/inputs/embeds/progress/meter/base", not forbidden_tags, repr(forbidden_tags))

    scripts = re.findall(r"<script\b[^>]*>", html, flags=re.IGNORECASE)
    check("markup: every <script> has src (no inline JS)", all("src=" in tag for tag in scripts) and len(scripts) > 0, repr(scripts))
    check("markup: no <style> blocks", "<style" not in html_lower, "inline style block")
    check("markup: no style= attribute", re.search(r"\sstyle\s*=", html, flags=re.IGNORECASE) is None, "inline style attribute")
    handlers = re.findall(r"\son[a-z]+\s*=", html, flags=re.IGNORECASE)
    check("markup: no inline event handlers", not handlers, repr(handlers[:5]))
    check("markup: no javascript:/data: URLs", "javascript:" not in html_lower and "data:" not in html_lower, "javascript:/data: present")

    images = re.findall(r"<img\b[^>]*>", html, flags=re.IGNORECASE)
    bad_imgs = [tag for tag in images if not re.search(r"\salt(?:=|\s|>)", tag, flags=re.IGNORECASE)]
    check("markup: every <img> has alt", not bad_imgs, repr(bad_imgs))

    attr_values = []
    for name in ("href", "src"):
        for match in re.finditer(rf"\s{name}\s*=\s*(?:\"([^\"]*)\"|'([^']*)'|([^\s>]+))", html, flags=re.IGNORECASE):
            attr_values.append(match.group(1) or match.group(2) or match.group(3) or "")
    bad_attrs = [value for value in attr_values if not (value.startswith("#") or value.startswith("/ui/assets/")) or "http" in value.lower() or "//" in value]
    check("markup: href/src are only #fragments or local /ui/assets/", not bad_attrs, repr(bad_attrs))
    check("markup: no external link/script/style refs", not re.search(r"<(?:link|script)\b[^>]*(?:href|src)\s*=\s*['\"]?(?://|https?:)", html, flags=re.IGNORECASE), "external resource element")

    # Visible text must stay honest (no fake metrics/timers/real refs)
    visible = strip_tags_text(html)
    bad_strings = [text for text in FORBIDDEN_TEXT_STRINGS if text in visible]
    check("copy: no fake metrics/claims/real refs", not bad_strings, repr(bad_strings))
    bad_patterns = []
    for pattern, label in FORBIDDEN_TEXT_PATTERNS:
        if re.search(pattern, visible, flags=re.IGNORECASE if label in ("GA claim",) else 0):
            bad_patterns.append(label)
    check("copy: no timer/state/percent/GA/count literals", not bad_patterns, repr(bad_patterns))

    # External/network/API/storage patterns across served HTML/JS/CSS
    css_all = "\n".join(css_texts)
    js_all = "\n".join(js_texts)
    all_text = html + "\n" + css_all + "\n" + js_all
    bad_css = [item for item in FORBIDDEN_CSS if item in css_all]
    check("CSS: no remote url/@import/font-face/gradients/keyframes", not bad_css, repr(bad_css))
    bad_js = [item for item in FORBIDDEN_JS if item in js_all]
    check("JS: no network/storage/HTML-injection/timer APIs", not bad_js, repr(bad_js))
    bad_proto = [item for item in ("http://", "https://", "ws://", "wss://") if item in js_all or item in css_all]
    check("JS/CSS: no remote URL schemes", not bad_proto, repr(bad_proto))
    bad_tokens = [item for item in FORBIDDEN_TOKEN_STRINGS if item in all_text]
    check("shell: no bearer token/Authorization/cookie strings", not bad_tokens, repr(bad_tokens))
    check("shell: no //content marker", "//content" not in all_text, "//content present")
    check("shell: no data-bearing API names in JS/CSS", not any(
        item in js_all or item in css_all for item in ("JSON.parse", "XMLHttpRequest", "WebSocket", "EventSource", "sendBeacon")
    ), "data-bearing API present")
    observed["shell"] = {
        "index_bytes": len(index_bytes),
        "assets": len(asset_paths),
        "buttons": len(buttons),
        "required_copy_lines": len(REQUIRED_COPY),
    }


def run_local(args, rec: Recorder, result: dict) -> int:
    binary_arg = args.bin or os.environ.get("ROWSER_BIN") or os.environ.get("BROWSER_BIN")
    if not binary_arg:
        raise GuardError("missing binary: pass --bin <rowser> or set ROWSER_BIN")
    binary = os.path.realpath(os.path.abspath(binary_arg))
    if not os.path.isfile(binary) or not os.access(binary, os.X_OK):
        raise GuardError(f"binary not found or not executable: {binary_arg}")
    if not os.path.isdir(TMP_BASE):
        raise GuardError(f"temp base missing: {TMP_BASE}")

    live_before = pid_alive(LIVE_PID)
    live_ports_before = pid_listening_ports(LIVE_PID) if live_before else set()
    if not live_before:
        raise GuardError(f"live relay pid {LIVE_PID} is not alive; refusing to run (expected host invariant)")
    result["environment"] = {
        "binary": binary,
        "binary_bytes": os.path.getsize(binary),
        "binary_sha256": sha256_file(binary),
    }
    result["guards"] = {
        "refused_ports": [LIVE_PORT],
        "live_pid": LIVE_PID,
        "live_pid_alive_before": live_before,
        "minimal_child_env": True,
        "never_reads": ["service.json", "env secrets", "relay-token value"],
        "process_group": "own start_new_session process group only",
        "edge_no_transform": False,
        "expected_index_cache_control": INDEX_CACHE,
        "expected_asset_cache_control": ASSET_CACHE,
        "allow_panel_root_303": False,
    }
    rec.check(f"guard: live relay pid {LIVE_PID} alive before", live_before, "pid missing")

    port = pick_free_port(live_ports_before, args.port)
    rec.check(f"guard: selected port {port} != 19988", port != LIVE_PORT, str(port))
    rec.check(f"guard: selected port {port} not held by pid {LIVE_PID}", port not in live_ports_before, repr(sorted(live_ports_before)))
    rec.check(f"guard: selected port {port} free on loopback", port_closed(port), "port already accepting")

    chrome_before = chrome_pids()
    zombies_before = zombie_pids()
    result["environment"].update(
        {
            "port": port,
            "live_pid": LIVE_PID,
            "live_ports_before": sorted(live_ports_before),
            "chrome_before": len(chrome_before),
            "zombies_before": len(zombies_before),
        }
    )

    root = tempfile.mkdtemp(prefix="f13-e5-smoke-", dir=TMP_BASE)
    result["environment"]["temp_root"] = root
    home = os.path.join(root, "home")
    logs = os.path.join(root, "logs")
    os.mkdir(home, 0o700)
    os.mkdir(logs, 0o700)
    os.chmod(home, 0o700)
    os.chmod(logs, 0o700)
    browse = os.path.join(root, "browse")
    serve_log = os.path.join(logs, "serve.log")

    child_env = {
        "PATH": "/usr/local/bin:/usr/bin:/bin",
        "LANG": "C.UTF-8",
        "HOME": home,
        "USERPROFILE": home,
        "XDG_CONFIG_HOME": os.path.join(root, "xdg-config"),
        "XDG_DATA_HOME": os.path.join(root, "xdg-data"),
        "XDG_STATE_HOME": os.path.join(root, "xdg-state"),
        "XDG_CACHE_HOME": os.path.join(root, "xdg-cache"),
        "OPENCODE_BROWSER_HOME": browse,
        "OPENCODE_BROWSER_PORT": str(port),
        "OPENCODE_BROWSER_AUTO_UPDATE": "off",
        "OPENCODE_BROWSER_UPDATE_CHECK": "0",
        "OPENCODE_BROWSER_AUTOSTART": "0",
    }

    def request(method: str, path: str, extra: list[tuple[str, str]], body: bytes | None = None) -> HttpResult:
        headers = [("Host", f"127.0.0.1:{port}"), ("Connection", "close")]
        headers.extend(extra)
        return raw_http("127.0.0.1", port, method, path, headers, body)

    proc = None
    log_fd = None
    stopped = False
    relay_children_before: list[int] | None = None
    try:
        log_fd = os.open(serve_log, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
        proc = subprocess.Popen(
            [binary, "serve"],
            env=child_env,
            stdin=subprocess.DEVNULL,
            stdout=log_fd,
            stderr=log_fd,
            cwd=root,
            start_new_session=True,
            close_fds=True,
        )
        os.close(log_fd)
        log_fd = None
        result["environment"]["relay_pid"] = proc.pid
        rec.check("relay: spawned in own process group/session", os.getpgid(proc.pid) == proc.pid, "pgid mismatch")
        rec.check("guard: spawned relay pid != live pid 558", proc.pid != LIVE_PID, str(proc.pid))

        # Wait for /version 200 or "relay listening"; tolerate 503 relay-starting.
        version = None
        last_status = None
        deadline = time.monotonic() + 15.0
        while time.monotonic() < deadline:
            if proc.poll() is not None:
                break
            try:
                probe = request("GET", "/version", [])
                last_status = probe.status
                if probe.status == 200:
                    version = probe.json()
                    break
            except (OSError, RuntimeError):
                pass
            time.sleep(0.05)
        if version is None:
            log_bytes = os.path.getsize(serve_log) if os.path.exists(serve_log) else 0
            rec.check("relay: /version 200 ready", False, f"rc={proc.poll()} last_status={last_status} log_bytes={log_bytes}")
            return 1
        rec.check("relay: /version 200 ready", True)
        rec.check("relay: /version pid is spawned relay pid", version.get("pid") == proc.pid, f"{version.get('pid')} vs {proc.pid}")
        rec.check("relay: /version runtime is rust", version.get("runtime") == "rust", repr(version.get("runtime")))
        rec.check("relay: /version extensionProtocol min/version 3", version.get("extensionProtocol") == {"min": 3, "version": 3}, repr(version.get("extensionProtocol")))
        rec.check("relay: /version pairing v3", version.get("pairing") == "opencode-browser-pairing-v3", repr(version.get("pairing")))
        result["environment"]["relay_version"] = {
            "version": version.get("version"),
            "buildId": version.get("buildId"),
            "runtime": version.get("runtime"),
            "extensionProtocol": version.get("extensionProtocol"),
            "pairing": version.get("pairing"),
            "managed": version.get("managed"),
        }

        observed = result.setdefault("observed", {})
        run_ui_contract(rec, request, "local", observed)

        # Existing routes stay intact.
        for path in ("/", "/version", "/version/"):
            resp = request("GET", path, [])
            parsed = None
            try:
                parsed = resp.json()
            except Exception:
                parsed = {}
            check = rec.check
            check(
                f"local: {path} 200 JSON version",
                resp.status == 200 and resp.get("content-type") == "application/json" and "version" in parsed and "extensionProtocol" in parsed,
                f"{resp.status} {resp.get('content-type')!r} {resp.body[:80]!r}",
            )
            check(
                f"local: {path} no Set-Cookie/Content-Encoding",
                resp.get("set-cookie") is None and resp.get("content-encoding") is None,
                f"{resp.get('set-cookie')!r} {resp.get('content-encoding')!r}",
            )
            if path == "/version":
                observed["version"] = {
                    "status": resp.status,
                    "version": parsed.get("version"),
                    "runtime": parsed.get("runtime"),
                    "pid": parsed.get("pid"),
                    "extensionProtocol": parsed.get("extensionProtocol"),
                    "pairing": parsed.get("pairing"),
                }
        tools = request("GET", "/tools", [])
        rec.check(
            "local: /tools 401 JSON unauthorized",
            tools.status == 401 and tools.get("content-type") == "application/json" and _json_code(tools) == "unauthorized",
            f"{tools.status} {tools.body[:80]!r}",
        )
        upper = request("GET", "/Uix", [])
        rec.check("local: /Uix 401", upper.status == 401, str(upper.status))

        # POST /ui* without a token falls to the Bearer gate.
        for path in ("/ui", "/ui/", "/ui/assets/x.js"):
            resp = request("POST", path, [], b"")
            rec.check(
                f"local: POST {path} 401 without token",
                resp.status == 401 and resp.get("content-type") == "application/json" and _json_code(resp) == "unauthorized",
                f"{resp.status} {resp.body[:80]!r}",
            )
            rec.check(
                f"local: POST {path} no Set-Cookie",
                resp.get("set-cookie") is None and resp.get("content-encoding") is None,
                f"{resp.get('set-cookie')!r}",
            )

        # Host gate: bad host, port mismatch, missing Host -> 403 JSON.
        for label, header_list in [
            ("bad host", [("Host", "evil.example"), ("Connection", "close")]),
            ("port mismatch", [("Host", "127.0.0.1:1"), ("Connection", "close")]),
            ("missing Host", [("Connection", "close")]),
        ]:
            resp = raw_http("127.0.0.1", port, "GET", "/ui/", header_list)
            parsed = None
            try:
                parsed = resp.json()
            except Exception:
                parsed = None
            rec.check(
                f"local: Host {label} -> 403 JSON",
                resp.status == 403 and isinstance(parsed, dict) and str(parsed.get("error", "")).startswith("Invalid Host header"),
                f"{resp.status} {resp.body[:80]!r}",
            )
        localhost = raw_http("127.0.0.1", port, "GET", "/ui/", [("Host", f"localhost:{port}"), ("Connection", "close")])
        rec.check(
            "local: Host localhost:<port> -> 200 text/html",
            localhost.status == 200 and localhost.get("content-type") == "text/html; charset=utf-8" and localhost.get("set-cookie") is None,
            f"{localhost.status} {localhost.get('content-type')!r}",
        )

        # Fetch-Site gate.
        cross = request("GET", "/ui/", [("Sec-Fetch-Site", "cross-site")])
        cross_json = None
        try:
            cross_json = cross.json()
        except Exception:
            cross_json = None
        rec.check(
            "local: Sec-Fetch-Site cross-site -> 403",
            cross.status == 403 and cross_json == {"error": "Cross-origin browser requests are not allowed"},
            f"{cross.status} {cross.body[:80]!r}",
        )
        for allowed in ("same-origin", "none"):
            resp = request("GET", "/ui/", [("Sec-Fetch-Site", allowed)])
            rec.check(
                f"local: Sec-Fetch-Site {allowed} -> 200",
                resp.status == 200 and resp.get("etag") == observed["ui_index"]["etag"] and resp.get("set-cookie") is None,
                f"{resp.status} {resp.get('etag')!r}",
            )
        relay_children_before = children_of(proc.pid)
    finally:
        if log_fd is not None:
            try:
                os.close(log_fd)
            except OSError:
                pass
        if proc is not None and not stopped and proc.poll() is None:
            stop_own_relay(proc)

    # Post-stop cleanliness / isolation assertions.
    rc = proc.poll()
    if rc is None:
        rec.check("stop: relay terminated", False, "process still running")
    else:
        rec.check("stop: relay exited after SIGTERM", True)
        rec.check("stop: relay clean exit code 0", rc == 0, f"returncode={rc}")
    result["environment"]["relay_returncode"] = rc
    rec.check(f"post: port {port} closed", port_closed(port), "port still accepting")
    rec.check("post: relay pid gone", proc.pid not in all_pids() and not os.path.exists(f"/proc/{proc.pid}"), "pid still present")
    group_left = group_pids(proc.pid)
    rec.check("post: no processes left in relay process group", not group_left, repr(group_left))
    rec.check("post: relay had no child processes (before stop)", relay_children_before == [], repr(relay_children_before))
    rec.check("post: no child processes of relay", not children_of(proc.pid), repr(children_of(proc.pid)))

    live_after = pid_alive(LIVE_PID)
    live_ports_after = pid_listening_ports(LIVE_PID) if live_after else set()
    rec.check(f"post: live relay pid {LIVE_PID} alive after", live_after, "pid 558 missing")
    rec.check("post: live relay port 19988 still held by pid 558", LIVE_PORT in live_ports_after, repr(sorted(live_ports_after)))
    result["environment"].update(
        {
            "live_alive_after": live_after,
            "live_ports_after": sorted(live_ports_after),
        }
    )

    chrome_after = chrome_pids()
    zombies_after = zombie_pids()
    rec.check("post: Chrome process count unchanged (no browser launched)", len(chrome_after) == len(chrome_before), f"{len(chrome_before)} -> {len(chrome_after)}")
    new_zombies = sorted(set(zombies_after) - set(zombies_before))
    rec.check("post: no new zombie processes", not new_zombies, repr(new_zombies))
    own_zombies = [pid for pid in children_of(os.getpid()) if (proc_stat_fields(pid) or ("",))[0] == "Z"]
    rec.check("post: no zombie children of smoke process", not own_zombies, repr(own_zombies))
    result["environment"].update(
        {
            "chrome_after": len(chrome_after),
            "zombies_after": len(zombies_after),
        }
    )

    # Temp root contents: only expected relay files; token never read (mode/size only).
    entries = tree_entries(root)
    files = [entry for entry in entries if entry["kind"] == "file"]
    dirs = [entry for entry in entries if entry["kind"] == "dir"]
    expected_files = {
        "logs/serve.log",
        "browse/logs/relay.log",
        "browse/relay-token",
        f"browse/relays/{port}/last-port.json",
        f"browse/relays/{port}/tabs.json",
    }
    file_paths = {entry["path"] for entry in files}
    unexpected_files = sorted(file_paths - expected_files)
    missing_files = sorted(expected_files - file_paths)
    rec.check("temp root: contains only expected relay files", not unexpected_files and not missing_files, f"unexpected={unexpected_files} missing={missing_files}")
    allowed_dirs = {
        "home",
        "logs",
        "browse",
        "browse/logs",
        "browse/relays",
        f"browse/relays/{port}",
        "xdg-config",
        "xdg-data",
        "xdg-state",
        "xdg-cache",
    }
    extra_dirs = sorted({entry["path"] for entry in dirs} - allowed_dirs)
    empty_xdg = all(not any(path == d or path.startswith(d + "/") for path in file_paths) for d in ("xdg-config", "xdg-data", "xdg-state", "xdg-cache"))
    rec.check("temp root: no unexpected directories (relay tree only; XDG empty)", not extra_dirs and empty_xdg, f"extra_dirs={extra_dirs} xdg_empty={empty_xdg}")
    rec.check("temp root: fake HOME remained empty", not any(path == "home" or path.startswith("home/") for path in file_paths), "files under fake HOME")
    rec.check("temp root: relay.json removed on stop", f"browse/relays/{port}/relay.json" not in file_paths, "relay.json still present")
    by_path = {entry["path"]: entry for entry in entries}
    token_mode = int(by_path.get("browse/relay-token", {}).get("mode", "0o0"), 8)
    token_size = by_path.get("browse/relay-token", {}).get("size", 0)
    rec.check("temp root: relay-token exists 0600 non-empty (value never read)", token_mode & 0o077 == 0 and token_size > 0, f"mode={oct(token_mode)} size={token_size}")
    log_entry = by_path.get("browse/logs/relay.log", {})
    log_mode = int(log_entry.get("mode", "0o0"), 8)
    rec.check("temp root: relay.log 0600", log_mode & 0o077 == 0, oct(log_mode))
    relay_dir_mode = int(by_path.get(f"browse/relays/{port}", {}).get("mode", "0o0"), 8)
    rec.check("temp root: per-relay state dir 0700", relay_dir_mode & 0o077 == 0, oct(relay_dir_mode))

    # Metadata-only log checks (never read the token file).
    try:
        relay_log = Path("browse/logs/relay.log")
        log_text = (Path(root) / relay_log).read_text(errors="replace")
    except OSError:
        log_text = ""
    rec.check("logs: relay.log records shutdown closed", "relay.shutdown.closed" in log_text, f"bytes={len(log_text)}")
    rec.check("logs: relay.log carries no token/auth strings", not any(s in log_text for s in ("Bearer", "Authorization", "relay-token=", "token=")), "suspicious log content")
    try:
        serve_text = Path(serve_log).read_text(errors="replace")
    except OSError:
        serve_text = ""
    rec.check("logs: serve.log shows relay listening and no secrets", "relay listening" in serve_text and not any(s in serve_text for s in ("Bearer", "Authorization", "relay-token=", "token=")), f"bytes={len(serve_text)}")
    result["environment"]["temp_files"] = entries
    result["environment"]["relay_log_bytes"] = len(log_text)
    return 0


def stop_own_relay(proc: subprocess.Popen) -> None:
    """SIGTERM only our own spawned process group (start_new_session made pgid == pid)."""
    try:
        if os.getpgid(proc.pid) != proc.pid:
            return
    except ProcessLookupError:
        return
    try:
        os.killpg(proc.pid, signal.SIGTERM)
    except ProcessLookupError:
        return
    try:
        proc.wait(timeout=10.0)
    except subprocess.TimeoutExpired:
        try:
            os.killpg(proc.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
        try:
            proc.wait(timeout=5.0)
        except subprocess.TimeoutExpired:
            pass


def _json_code(resp: HttpResult):
    try:
        parsed = resp.json()
    except Exception:
        return None
    return parsed.get("code") if isinstance(parsed, dict) else None


def parse_public_base(url: str) -> dict:
    parts = urllib.parse.urlsplit(url.strip())
    if parts.scheme not in ("http", "https"):
        raise GuardError("--url must be http:// or https://")
    if not parts.hostname:
        raise GuardError("--url has no host")
    if parts.username is not None or parts.password is not None:
        raise GuardError("--url must not carry credentials/userinfo")
    if parts.query or parts.fragment:
        raise GuardError("--url must be a base origin without query or fragment")
    if parts.path not in ("", "/"):
        raise GuardError("--url must be a base origin without a path (for example https://host)")
    try:
        port = parts.port or (443 if parts.scheme == "https" else 80)
    except ValueError as exc:
        raise GuardError("--url has an invalid port") from exc
    if port <= 0 or port > 65535:
        raise GuardError("--url has an invalid port")
    if port == LIVE_PORT:
        raise GuardError("refusing --url targeting live relay port 19988")
    if parts.hostname in ("localhost", "127.0.0.1", "::1") and port in pid_listening_ports(LIVE_PID):
        raise GuardError("refusing --url targeting a port held by live relay pid 558")
    netloc = parts.netloc
    return {
        "scheme": parts.scheme,
        "host": parts.hostname,
        "port": port,
        "netloc": netloc,
        "base": f"{parts.scheme}://{netloc}",
    }


def run_public(args, rec: Recorder, result: dict) -> int:
    target = parse_public_base(args.url)
    result["environment"] = {
        "base_url": target["base"],
        "scheme": target["scheme"],
        "tls_verified": target["scheme"] == "https",
        "token_sent": False,
    }
    index_cache, asset_cache = expected_caches(bool(args.edge_no_transform))
    result["guards"] = {
        "read_only_methods": ["GET", "HEAD"],
        "sends_token": False,
        "sends_cookie": False,
        "follows_redirects": False,
        "tls_verify": True,
        "refused_schemes": "non-http(s)",
        "refused_userinfo": True,
        "refused_ports": [LIVE_PORT],
        "edge_no_transform": bool(args.edge_no_transform),
        "expected_index_cache_control": index_cache,
        "expected_asset_cache_control": asset_cache,
        "allow_panel_root_303": bool(args.allow_panel_root_303),
    }
    rec.check("guard: --url is http(s) base origin", target["scheme"] in ("http", "https"), target["scheme"])
    rec.check("guard: --url target port != 19988", target["port"] != LIVE_PORT, str(target["port"]))

    def request(method: str, path: str, extra: list[tuple[str, str]], body: bytes | None = None) -> HttpResult:
        if method not in ("GET", "HEAD"):
            raise GuardError("public/staging smoke is read-only (GET/HEAD only)")
        headers = [
            ("Host", target["netloc"]),
            ("Connection", "close"),
            ("Accept-Encoding", "gzip"),
        ]
        headers.extend(extra)
        return raw_http(
            target["host"],
            target["port"],
            method,
            path,
            headers,
            body=None,
            use_tls=target["scheme"] == "https",
        )

    observed = result.setdefault("observed", {})
    # Prove the origin answers TLS with a verified certificate before checks.
    probe = request("GET", "/ui/", [])
    rec.check("public: TLS handshake + certificate verification succeeded", target["scheme"] != "https" or probe.status in (200, 301, 302, 307, 308), f"status={probe.status}")
    run_ui_contract(rec, request, "public", observed, index_cache=index_cache, asset_cache=asset_cache)

    # Public route allowlist: probes must be denied (4xx, never 200, no version JSON).
    # --allow-panel-root-303 applies solely to `/` (shared panel root -> 303 /login).
    for path in ("/", "/version", "/version/", "/tools", "/tools/list", "/extension", "/shutdown"):
        resp = request("GET", path, [])
        allow_root = bool(args.allow_panel_root_303) and path == "/"
        denied = public_probe_denied(resp.status, resp.get("location"), resp.body, allow_root)
        label = (
            "public: probe / denied (4xx or 303->/login under --allow-panel-root-303, no version JSON)"
            if allow_root
            else f"public: probe {path} denied (4xx, no version JSON)"
        )
        rec.check(
            label,
            denied,
            f"status={resp.status} location={resp.get('location')!r} body={resp.body[:80]!r}",
        )
    return 0


def run_self_test(rec: Recorder, result: dict) -> int:
    """Pure-helper cases only: no network, no binary, no relay."""
    result["guards"] = {
        "network": False,
        "binary_launched": False,
        "edge_no_transform": False,
        "expected_index_cache_control": INDEX_CACHE,
        "expected_asset_cache_control": ASSET_CACHE,
        "allow_panel_root_303": False,
    }
    strict_index, strict_asset = expected_caches(False)
    edge_index, edge_asset = expected_caches(True)
    rec.check("self-test: strict expected caches unchanged", (strict_index, strict_asset) == (INDEX_CACHE, ASSET_CACHE), repr((strict_index, strict_asset)))
    rec.check("self-test: edge expected caches are the exact recorded strings", (edge_index, edge_asset) == (INDEX_CACHE_EDGE, ASSET_CACHE_EDGE), repr((edge_index, edge_asset)))
    # Strict mode rejects every edge string.
    rec.check("self-test: strict index rejects edge string", not cache_matches(INDEX_CACHE_EDGE, strict_index))
    rec.check("self-test: strict asset rejects edge string", not cache_matches(ASSET_CACHE_EDGE, strict_asset))
    rec.check("self-test: strict index accepts local string", cache_matches(INDEX_CACHE, strict_index))
    rec.check("self-test: strict asset accepts local string", cache_matches(ASSET_CACHE, strict_asset))
    # Edge mode accepts only the exact edge strings.
    rec.check("self-test: edge index accepts exact edge string", cache_matches(INDEX_CACHE_EDGE, edge_index))
    rec.check("self-test: edge asset accepts exact edge string", cache_matches(ASSET_CACHE_EDGE, edge_asset))
    for bad in (
        INDEX_CACHE,
        "no-cache, private",
        "no-transform, no-cache",
        "no-transform",
        "no-cache, no-transform, no-transform",
        "no-cache,no-transform",
        None,
    ):
        rec.check(f"self-test: edge index rejects {bad!r}", not cache_matches(bad, edge_index))
    for bad in (
        ASSET_CACHE,
        "public, max-age=31536000, immutable, private",
        "immutable, public, max-age=31536000, no-transform",
        "no-transform",
        "public, max-age=31536000, immutable, no-transform, no-transform",
        None,
    ):
        rec.check(f"self-test: edge asset rejects {bad!r}", not cache_matches(bad, edge_asset))
    # Panel-root predicate: 303->/login only under the flag, only as denied-with-no-version.
    rec.check("self-test: probe 4xx denied (strict)", public_probe_denied(404, None, b"{}", False))
    rec.check("self-test: probe 200 never denied", not public_probe_denied(200, None, b"{}", True))
    rec.check("self-test: probe 303->/login denied only under flag", public_probe_denied(303, "/login", b"", True) and not public_probe_denied(303, "/login", b"", False))
    rec.check("self-test: probe 303 absolute ->/login denied under flag", public_probe_denied(303, "https://example.invalid/login", b"", True))
    rec.check("self-test: probe other-3xx rejected under flag", not public_probe_denied(302, "/login", b"", True) and not public_probe_denied(303, "/other", b"", True))
    rec.check("self-test: probe 303->/login with version JSON rejected", not public_probe_denied(303, "/login", b'"version"', True))
    rec.check("self-test: probe 4xx still denied under flag", public_probe_denied(401, None, b"{}", True))
    # Flag scoping is fail-closed.
    for url_present, edge, allow, should_raise in (
        (False, True, False, True),
        (False, False, True, True),
        (False, True, True, True),
        (True, True, True, False),
        (False, False, False, False),
    ):
        raised = False
        try:
            check_flag_combination(url_present, edge, allow)
        except GuardError:
            raised = True
        rec.check(f"self-test: flag scope url={url_present} edge={edge} allow303={allow} raises={should_raise}", raised == should_raise)
    # /ui/ security contract constants untouched by the edge opt-in.
    rec.check(
        "self-test: CSP exact string unchanged",
        CSP
        == "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' blob:; "
        "connect-src 'self' ws://127.0.0.1:*; font-src 'none'; object-src 'none'; "
        "base-uri 'none'; form-action 'none'; frame-ancestors 'none'",
    )
    rec.check("self-test: local cache constants unchanged", INDEX_CACHE == "no-cache" and ASSET_CACHE == "public, max-age=31536000, immutable")
    return 0


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description=(
            "Isolated /ui/ static-shell smoke for Rowser (local default, or operator-gated "
            "read-only --url public/staging mode). Stdlib only; refuses 19988/live pid 558."
        ),
        epilog=(
            "Local example: ROWSER_BIN=/path/to/rowser python3 scripts/deploy/smoke_ui.py --out /tmp/opencode/f13-e5-results/smoke.json\n"
            "Public mode requires operator gates C13 (hostname/auth/tenancy) and OP-11 (Railway cost/mutation) first.\n"
            "Operator-window public example (temporary Railway edge only): python3 scripts/deploy/smoke_ui.py --url https://<host> --edge-no-transform --allow-panel-root-303 --out <workdir>/smoke-ui-public.json"
        ),
    )
    parser.add_argument("--bin", help="rowser binary path (default: env ROWSER_BIN; required in local mode)")
    parser.add_argument("--port", type=int, default=None, help="explicit loopback port (default: pick free; 19988 refused)")
    parser.add_argument("--url", help="operator-gated public/staging base origin, e.g. https://host (read-only GET/HEAD, no token)")
    parser.add_argument(
        "--edge-no-transform",
        action="store_true",
        help="public --url mode only: accept exactly `no-cache, no-transform` (index) and `public, max-age=31536000, immutable, no-transform` (assets)",
    )
    parser.add_argument(
        "--allow-panel-root-303",
        action="store_true",
        help="public --url mode only: `/` probe also passes on 303 -> */login with no version JSON (shared panel root)",
    )
    parser.add_argument("--self-test", action="store_true", help="pure-helper self-test only: no network, no binary")
    parser.add_argument("--out", help="write JSON result+summary to this path (parent dirs created; keep outside repo)")
    return parser


def write_result(path: str | None, result: dict) -> None:
    text = json.dumps(result, indent=2, ensure_ascii=False) + "\n"
    if path:
        out = os.path.abspath(path)
        os.makedirs(os.path.dirname(out), exist_ok=True)
        with open(out, "w", encoding="utf-8") as handle:
            handle.write(text)
    else:
        print(text, end="")


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    if args.url and args.bin:
        print("smoke_ui.py: use either --bin (local) or --url (public/staging), not both", file=sys.stderr)
        return 2
    if args.self_test and (args.url or args.bin or args.edge_no_transform or args.allow_panel_root_303):
        print("smoke_ui.py: --self-test takes no --bin/--url/--edge-no-transform/--allow-panel-root-303", file=sys.stderr)
        return 2
    rec = Recorder()
    started = time.monotonic()
    result = {
        "schema": "rowser-smoke-ui-1",
        "mode": "self-test" if args.self_test else ("url" if args.url else "local"),
        "started_at": datetime.datetime.now(datetime.timezone.utc).isoformat(),
        "result": "FAIL",
        "summary": {},
        "checks": rec.checks,
    }
    exit_code = 1
    try:
        check_flag_combination(bool(args.url), bool(args.edge_no_transform), bool(args.allow_panel_root_303))
        if args.self_test:
            exit_code = run_self_test(rec, result)
        elif args.url:
            exit_code = run_public(args, rec, result)
        else:
            exit_code = run_local(args, rec, result)
    except GuardError as exc:
        rec.check(f"guard refusal: {exc}", False, str(exc))
        exit_code = 2
    except Exception as exc:  # fail closed and still write JSON
        rec.check(f"fatal: {type(exc).__name__}", False, str(exc))
        exit_code = 1
    summary = rec.summary()
    passed = exit_code == 0 and summary["failed"] == 0 and summary["total"] > 0
    result["summary"] = summary
    result["result"] = "PASS" if passed else "FAIL"
    result["duration_ms"] = round((time.monotonic() - started) * 1000, 1)
    result["finished_at"] = datetime.datetime.now(datetime.timezone.utc).isoformat()
    write_result(args.out, result)
    line = f"SUMMARY mode={result['mode']} total={summary['total']} passed={summary['passed']} failed={summary['failed']} result={result['result']}"
    print(line)
    return 0 if passed else exit_code or 1


if __name__ == "__main__":
    sys.exit(main())
