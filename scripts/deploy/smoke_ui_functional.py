#!/usr/bin/env python3
"""Read-only functional smoke for the deployed Rowser /ui/ app.

This is the functional companion to the legacy static `scripts/deploy/smoke_ui.py`;
it does not modify or weaken it. It checks the post-deploy app shell, not the legacy
static preview:

  * strict CSP (default-src 'none'; script-src 'self'; no inline/eval; no ws://127.0.0.1),
    nosniff, referrer policy, index no-cache + ETag, HEAD/ETag/304;
  * same-origin script/style/icon assets only, content types by extension, no external
    script/style origins, no inline <script> bodies, no inline event handlers,
    no javascript: URLs;
  * no legacy static-shell markers ("static preview", "Pilot 0.0.1", ...),
    no secret-like strings, and the JS bundle references /api/rowser
    (functional-app marker; override with --allow-missing-api-marker);
  * unauthenticated GET /api/rowser/me and /api/rowser/chats answer 401 JSON with
    Cache-Control no-store and an error object.

Read-only: GET/HEAD only, no token, no cookie, no Authorization header, no login.
Refuses port 19988, userinfo, query/fragment. HTTPS by default; --allow-http exists
only for local fixtures. Rate is bounded (one pass over the index plus assets).

Usage:
  python3 scripts/deploy/smoke_ui_functional.py --url https://host [--out result.json]
  python3 scripts/deploy/smoke_ui_functional.py --self-test
"""

from __future__ import annotations

import argparse
import http.client
import json
import re
import sys
import time
import urllib.parse
from pathlib import Path

LIVE_PORT = 19988
MAX_INDEX_BYTES = 200 * 1024
MAX_ASSET_BYTES = 2 * 1024 * 1024
MAX_ASSETS = 12
MAX_BODY_TOTAL = 3 * 1024 * 1024

DEFAULT_FORBID = [
    "static preview",
    "pilot 0.0.1",
    "open operator gate",
    "q2/op-5",
]

STRONG_SECRET_PATTERNS = [
    ("opencode-key", re.compile(r"oc_sk_[A-Za-z0-9_-]{8,}")),
    ("bearer", re.compile(r"\bBearer\s+[A-Za-z0-9._~+/-]{12,}", re.I)),
    ("sk-key", re.compile(r"\bsk-[A-Za-z0-9_-]{16,}")),
]
WEAK_SECRET_PATTERNS = [
    ("key-assignment", re.compile(r"""(?i)\b(api[_-]?key|secret|token|password)\b\s*[:=]\s*['"][^'"]{12,}['"]""")),
]

MIME_BY_EXT = {
    "js": "text/javascript",
    "mjs": "text/javascript",
    "css": "text/css",
    "png": "image/png",
    "svg": "image/svg+xml",
    "ico": "image/",
    "json": "application/json",
    "webmanifest": "application/manifest+json",
}


class Result:
    def __init__(self, status: int, headers: list[tuple[str, str]], body: bytes):
        self.status = status
        self.headers = headers
        self.body = body

    def get(self, name: str) -> str | None:
        needle = name.lower()
        for key, value in self.headers:
            if key.lower() == needle:
                return value
        return None

    def all(self, name: str) -> list[str]:
        needle = name.lower()
        return [value for key, value in self.headers if key.lower() == needle]


class Recorder:
    def __init__(self) -> None:
        self.checks: list[dict] = []

    def check(self, name: str, ok: bool, detail: str = "") -> bool:
        self.checks.append({"name": name, "ok": bool(ok), "detail": detail})
        return bool(ok)

    def summary(self) -> dict:
        total = len(self.checks)
        passed = sum(1 for c in self.checks if c["ok"])
        return {"total": total, "passed": passed, "failed": total - passed}


def request(url: str, method: str = "GET", headers: dict[str, str] | None = None, timeout: float = 15.0) -> Result:
    parsed = urllib.parse.urlsplit(url)
    if parsed.scheme not in ("http", "https"):
        raise ValueError(f"unsupported scheme: {parsed.scheme}")
    conn_cls = http.client.HTTPSConnection if parsed.scheme == "https" else http.client.HTTPConnection
    conn = conn_cls(parsed.hostname, parsed.port, timeout=timeout)
    path = urllib.parse.urlunsplit(("", "", parsed.path or "/", parsed.query, ""))
    try:
        conn.request(method, path, headers=headers or {})
        resp = conn.getresponse()
        body = resp.read(MAX_ASSET_BYTES) if method != "HEAD" else b""
        return Result(resp.status, resp.getheaders(), body)
    finally:
        conn.close()


def parse_base(raw: str, allow_http: bool) -> str:
    parsed = urllib.parse.urlsplit(raw)
    if parsed.scheme not in ("http", "https"):
        raise ValueError("--url must be http(s)")
    if parsed.scheme == "http" and not allow_http:
        raise ValueError("http requires --allow-http (local fixtures only)")
    if parsed.username or parsed.password:
        raise ValueError("--url must not carry userinfo")
    try:
        port = parsed.port
    except ValueError:
        raise ValueError("--url has an invalid port") from None
    if port == LIVE_PORT:
        raise ValueError("refusing live relay port 19988")
    if parsed.query or parsed.fragment:
        raise ValueError("--url must not carry query/fragment")
    if parsed.path not in ("", "/"):
        raise ValueError("--url must be a base origin (no path)")
    return f"{parsed.scheme}://{parsed.netloc}"


def attr_value(tag: str, name: str) -> str | None:
    match = re.search(rf"\b{re.escape(name)}\s*=\s*(?:\"([^\"]*)\"|'([^']*)'|([^\s>]+))", tag, re.I)
    if not match:
        return None
    return match.group(1) if match.group(1) is not None else match.group(2) if match.group(2) is not None else match.group(3)


def same_origin(url: str, origin: str) -> bool:
    try:
        left, right = urllib.parse.urlsplit(url), urllib.parse.urlsplit(origin)
        return left.scheme in ("http", "https") and (left.scheme, left.netloc) == (right.scheme, right.netloc)
    except ValueError:
        return False


def extract_assets(html: str, base_url: str) -> list[tuple[str, str]]:
    """Return (kind, absolute URL) for script/link/img assets, resolved against base_url, deduped."""
    found: list[tuple[str, str]] = []
    seen: set[str] = set()
    for match in re.finditer(r"<(script|link|img)\b[^>]*>", html, re.I):
        tag = match.group(0)
        kind = match.group(1).lower()
        raw = attr_value(tag, "src") if kind != "link" else attr_value(tag, "href")
        if not raw or raw.startswith(("data:", "javascript:")):
            continue
        if kind == "link":
            rel = (attr_value(tag, "rel") or "").lower().split()
            if not set(rel) & {"stylesheet", "icon", "manifest", "apple-touch-icon", "modulepreload"}:
                continue
        absolute = urllib.parse.urljoin(base_url, raw)
        if absolute in seen:
            continue
        seen.add(absolute)
        found.append((kind, absolute))
    return found


def parse_csp(value: str) -> dict[str, list[str]]:
    directives: dict[str, list[str]] = {}
    for part in value.split(";"):
        bits = part.strip().split()
        if bits:
            directives[bits[0].lower()] = [b.lower() for b in bits[1:]]
    return directives


def check_csp(value: str | None) -> list[str]:
    if not value:
        return ["missing Content-Security-Policy"]
    errors: list[str] = []
    directives = parse_csp(value)

    def require(name: str, exact: list[str] | None = None) -> None:
        if name not in directives:
            errors.append(f"CSP missing {name}")
        elif exact is not None and directives[name] != exact:
            errors.append(f"CSP {name} is {directives[name]!r}, expected {exact!r}")

    require("default-src", ["'none'"])
    require("object-src", ["'none'"])
    require("base-uri", ["'none'"])
    require("form-action", ["'none'"])
    require("frame-ancestors", ["'none'"])
    script = directives.get("script-src")
    if script is None:
        errors.append("CSP missing script-src")
    else:
        if "'self'" not in script:
            errors.append("CSP script-src lacks 'self'")
        if "'unsafe-inline'" in script or "'unsafe-eval'" in script:
            errors.append("CSP script-src allows unsafe-inline/unsafe-eval")
        external = [s for s in script if not s.startswith("'") and s != "self"]
        if external:
            errors.append(f"CSP script-src has external sources: {external}")
    style = directives.get("style-src")
    if style is None:
        errors.append("CSP missing style-src")
    elif "'unsafe-inline'" in style:
        errors.append("CSP style-src allows unsafe-inline")
    connect = directives.get("connect-src")
    if connect is None:
        errors.append("CSP missing connect-src")
    else:
        bad = [s for s in connect if s.startswith("ws:") or s.startswith("wss:") or s.startswith("http://") or s.startswith("https://")]
        if bad:
            errors.append(f"CSP connect-src has non-self sources: {bad}")
        if "'self'" not in connect:
            errors.append("CSP connect-src lacks 'self'")
    for name, sources in directives.items():
        if "'unsafe-inline'" in sources and name in ("script-src-elem", "script-src-attr", "style-src-elem", "style-src-attr"):
            errors.append(f"CSP {name} allows unsafe-inline")
    return errors


def scan_text(text: str, *, weak_secrets: bool) -> list[str]:
    errors: list[str] = []
    for name, pattern in STRONG_SECRET_PATTERNS:
        if pattern.search(text):
            errors.append(f"secret-like pattern: {name}")
    if weak_secrets:
        for name, pattern in WEAK_SECRET_PATTERNS:
            if pattern.search(text):
                errors.append(f"secret-like pattern: {name}")
    return errors


def scan_html(html: str, base_url: str) -> list[str]:
    origin = urllib.parse.urlsplit(base_url)
    origin_root = f"{origin.scheme}://{origin.netloc}"
    errors: list[str] = []
    for match in re.finditer(r"<script\b([^>]*)>(.*?)</script>", html, re.I | re.S):
        attrs, body = match.group(1), match.group(2)
        src = attr_value(attrs, "src")
        if not src and body.strip():
            errors.append("inline <script> body (CSP script-src 'self' forbids it)")
        if src:
            absolute = urllib.parse.urljoin(base_url, src)
            if not same_origin(absolute, origin_root):
                errors.append(f"external script origin: {urllib.parse.urlsplit(absolute).scheme}://{urllib.parse.urlsplit(absolute).netloc}")
    if re.search(r"\son[a-z]+\s*=", html, re.I):
        errors.append("inline event handler attribute (on*=)")
    if re.search(r"javascript\s*:", html, re.I):
        errors.append("javascript: URL")
    for kind, absolute in extract_assets(html, base_url):
        if not same_origin(absolute, origin_root):
            errors.append(f"external {kind} origin: {urllib.parse.urlsplit(absolute).scheme}://{urllib.parse.urlsplit(absolute).netloc}")
    return errors


def expected_mime(path: str) -> str | None:
    ext = path.rsplit(".", 1)[-1].lower() if "." in path.rsplit("/", 1)[-1] else ""
    return MIME_BY_EXT.get(ext)


def mime_matches(content_type: str | None, expected: str | None) -> bool:
    if not expected:
        return True
    if not content_type:
        return False
    return content_type.lower().startswith(expected)


def run_main(args: argparse.Namespace, rec: Recorder) -> int:
    try:
        origin = parse_base(args.url, args.allow_http)
    except ValueError as exc:
        print(f"REFUSE: {exc}", file=sys.stderr)
        return 2
    ui_url = origin + "/ui/"
    result: dict = {"url": args.url, "origin": origin, "checks": rec.checks}
    try:
        root = request(origin + "/ui")
        rec.check("/ui redirect or direct", root.status in (200, 301, 302, 307, 308), f"status {root.status}")
        if root.status in (301, 302, 307, 308):
            location = urllib.parse.urlsplit(root.get("location") or "")
            rec.check("/ui redirect target", location.path == "/ui/", f"path {location.path or '<none>'}")

        index = request(ui_url, headers={"Accept": "text/html"})
        rec.check("/ui/ status", index.status == 200, f"status {index.status}")
        if index.status != 200:
            return finish(args, rec, result)
        rec.check("/ui/ content-type", (index.get("content-type") or "").startswith("text/html"), index.get("content-type") or "<none>")
        rec.check("/ui/ size cap", len(index.body) <= MAX_INDEX_BYTES, f"{len(index.body)} B")
        for error in check_csp(index.get("content-security-policy")):
            rec.check("CSP", False, error)
        if not check_csp(index.get("content-security-policy")):
            rec.check("CSP", True, "strict")
        rec.check("nosniff", (index.get("x-content-type-options") or "").lower() == "nosniff", index.get("x-content-type-options") or "<none>")
        rec.check("referrer-policy present", bool(index.get("referrer-policy")), index.get("referrer-policy") or "<none>")
        cache = index.get("cache-control") or ""
        rec.check("index cache-control no-cache", "no-cache" in cache, cache or "<none>")
        etag = index.get("etag")
        rec.check("index ETag", bool(etag), etag or "<none>")
        if origin.startswith("https://"):
            if index.get("strict-transport-security"):
                rec.check("HSTS", True, "present")
            else:
                rec.check("HSTS (warning)", True, "absent (not required by this smoke)")
        cookie_names = sorted({value.split("=", 1)[0].strip() for value in index.all("set-cookie")})
        rec.check("/ui/ sets no cookie", not cookie_names, ",".join(cookie_names) or "none")

        html = index.body.decode("utf-8", errors="replace")
        rec.check("<main> landmark", bool(re.search(r"<main\b|role\s*=\s*[\"']main[\"']", html, re.I)), "")
        module = re.search(r"<script\b[^>]*\btype\s*=\s*[\"']module[\"'][^>]*>", html, re.I)
        rec.check("module script present", bool(module), "")
        for error in scan_html(html, ui_url):
            rec.check("HTML scan", False, error)
        if not scan_html(html, ui_url):
            rec.check("HTML scan", True, "no inline/external script or handler")
        for error in scan_text(html, weak_secrets=True):
            rec.check("HTML secret scan", False, error)
        if not scan_text(html, weak_secrets=True):
            rec.check("HTML secret scan", True, "clean")
        lowered = html.lower()
        for marker in args.forbid:
            rec.check("forbidden marker", marker.lower() not in lowered, marker)
        for marker in args.require:
            rec.check("required marker", marker in html, marker)

        if etag:
            head = request(ui_url, method="HEAD")
            rec.check("HEAD /ui/", head.status == 200 and head.get("etag") == etag, f"status {head.status} etag {head.get('etag')}")
            revalidated = request(ui_url, headers={"If-None-Match": etag})
            rec.check("ETag revalidation 304", revalidated.status == 304, f"status {revalidated.status}")

        assets = extract_assets(html, ui_url)[: args.max_assets]
        rec.check("same-origin assets discovered", bool(assets), f"{len(assets)}")
        total_bytes = 0
        js_texts: list[str] = []
        for kind, absolute in assets:
            asset = request(absolute)
            path = urllib.parse.urlsplit(absolute).path
            rec.check(f"asset {path} status", asset.status == 200, f"status {asset.status}")
            if asset.status != 200:
                continue
            expected = expected_mime(path)
            rec.check(f"asset {path} content-type", mime_matches(asset.get("content-type"), expected), f"{asset.get('content-type') or '<none>'} expected {expected or 'any'}")
            rec.check(f"asset {path} size cap", len(asset.body) <= MAX_ASSET_BYTES, f"{len(asset.body)} B")
            total_bytes += len(asset.body)
            if path.endswith((".js", ".mjs")):
                rec.check(f"asset {path} ETag", bool(asset.get("etag")), asset.get("etag") or "<none>")
                js_texts.append(asset.body.decode("utf-8", errors="replace"))
            if expected in ("text/javascript", "text/css"):
                for error in scan_text(asset.body.decode("utf-8", errors="replace"), weak_secrets=False):
                    rec.check(f"asset {path} secret scan", False, error)
        rec.check("assets total size cap", total_bytes <= MAX_BODY_TOTAL, f"{total_bytes} B")
        js_all = "\n".join(js_texts)
        if not args.allow_missing_api_marker:
            rec.check("JS references /api/rowser", "/api/rowser" in js_all, "functional-app marker")

        for api_path in ("/api/rowser/me", "/api/rowser/chats"):
            api = request(origin + api_path, headers={"Accept": "application/json"})
            rec.check(f"{api_path} status 401", api.status == 401, f"status {api.status}")
            rec.check(f"{api_path} JSON", "json" in (api.get("content-type") or "").lower(), api.get("content-type") or "<none>")
            api_cache = api.get("cache-control") or ""
            rec.check(f"{api_path} no-store", "no-store" in api_cache, api_cache or "<none>")
            body = api.body.decode("utf-8", errors="replace")
            for error in scan_text(body, weak_secrets=True):
                rec.check(f"{api_path} secret scan", False, error)
            try:
                parsed = json.loads(body)
                error_obj = parsed.get("error") if isinstance(parsed, dict) else None
                rec.check(f"{api_path} error shape", isinstance(error_obj, dict) and isinstance(error_obj.get("code"), str), "error.code present")
            except (ValueError, AttributeError):
                rec.check(f"{api_path} error shape", False, "unparsable JSON")

        result["observed"] = {
            "index": {
                "status": index.status,
                "content_type": index.get("content-type"),
                "cache_control": index.get("cache-control"),
                "etag": etag,
                "bytes": len(index.body),
                "csp": index.get("content-security-policy"),
            },
            "assets": [url for _, url in assets],
        }
        return finish(args, rec, result)
    except OSError as exc:
        rec.check("network", False, f"{type(exc).__name__}: {exc}")
        return finish(args, rec, result)


def finish(args: argparse.Namespace, rec: Recorder, result: dict) -> int:
    summary = rec.summary()
    result["checks"] = rec.checks
    result["summary"] = summary
    result["ok"] = summary["failed"] == 0
    if args.out:
        out = Path(args.out)
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    for check in rec.checks:
        if not check["ok"]:
            print(f"FAIL {check['name']}: {check['detail']}")
    print(f"SUMMARY total={summary['total']} passed={summary['passed']} failed={summary['failed']}")
    return 0 if result["ok"] else 1


def run_self_test(rec: Recorder) -> int:
    cases = [
        ("parse https", parse_base("https://example.com", False) == "https://example.com"),
        ("parse path rejected", raises(lambda: parse_base("https://example.com/x", False))),
        ("parse 19988 rejected", raises(lambda: parse_base("http://127.0.0.1:19988", True))),
        ("parse userinfo rejected", raises(lambda: parse_base("https://u:p@example.com", False))),
        ("parse http gated", raises(lambda: parse_base("http://127.0.0.1:8080", False))),
        (
            "strict CSP accepted",
            check_csp("default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; object-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'") == [],
        ),
        (
            "unsafe-inline rejected",
            check_csp("default-src 'none'; script-src 'self' 'unsafe-inline'; style-src 'self'; connect-src 'self'; object-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'") != [],
        ),
        (
            "ws loopback rejected",
            check_csp("default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self' ws://127.0.0.1:*; object-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'") != [],
        ),
        ("missing CSP rejected", check_csp(None) != []),
        (
            "assets extracted",
            [url for _, url in extract_assets('<script type="module" src="/ui/assets/a-abc123.js"></script><link rel="stylesheet" href="/ui/assets/b-def456.css"><a href="/x">x</a>', "https://h/ui/")] == ["https://h/ui/assets/a-abc123.js", "https://h/ui/assets/b-def456.css"],
        ),
        ("inline script detected", scan_html("<script>alert(1)</script>", "https://h") != []),
        ("handler detected", scan_html("<button onclick=\"x()\">x</button>", "https://h") != []),
        ("clean html", scan_html('<main><script type="module" src="/ui/a.js"></script></main>', "https://h") == []),
        ("strong secret found", scan_text("oc_sk_abcdefgh123", weak_secrets=False) != []),
        ("bearer found", scan_text("Authorization: Bearer abcdefghijklmn", weak_secrets=False) != []),
        ("weak only when asked", scan_text('api_key="abcdefghijklmnop"', weak_secrets=False) == [] and scan_text('api_key="abcdefghijklmnop"', weak_secrets=True) != []),
        ("mime js", mime_matches("text/javascript; charset=utf-8", expected_mime("/a/x.js"))),
        ("mime wrong", not mime_matches("text/html", expected_mime("/a/x.js"))),
    ]
    for name, ok in cases:
        rec.check(name, ok)
    summary = rec.summary()
    print(f"SUMMARY total={summary['total']} passed={summary['passed']} failed={summary['failed']}")
    return 0 if summary["failed"] == 0 else 1


def raises(fn) -> bool:
    try:
        fn()
    except ValueError:
        return True
    return False


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description="Read-only functional /ui/ smoke (post-deploy companion to smoke_ui.py).")
    parser.add_argument("--url", help="public base origin, e.g. https://host (read-only GET/HEAD, no token)")
    parser.add_argument("--out", help="write JSON result+summary to this path (keep outside the repo)")
    parser.add_argument("--allow-http", action="store_true", help="allow http:// (local fixtures only)")
    parser.add_argument("--timeout", type=float, default=15.0, help="per-request timeout seconds (default 15)")
    parser.add_argument("--max-assets", type=int, default=MAX_ASSETS, help=f"max assets to fetch (default {MAX_ASSETS})")
    parser.add_argument("--require", action="append", default=[], help="extra required HTML marker (repeatable)")
    parser.add_argument("--forbid", action="append", default=[], help="forbidden HTML marker (repeatable; replaces defaults)")
    parser.add_argument("--allow-missing-api-marker", action="store_true", help="do not require /api/rowser in the JS bundle")
    parser.add_argument("--self-test", action="store_true", help="pure helper self-test, no network")
    return parser


def main(argv: list[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    rec = Recorder()
    if args.self_test:
        return run_self_test(rec)
    if not args.url:
        parser.error("--url is required unless --self-test")
    if args.max_assets < 0 or args.max_assets > 64:
        parser.error("--max-assets must be 0..64")
    if not args.forbid:
        args.forbid = list(DEFAULT_FORBID)
    return run_main(args, rec)


if __name__ == "__main__":
    sys.exit(main())
