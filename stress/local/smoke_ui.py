#!/usr/bin/env python3
"""Parameterized smoke assertions for an isolated Rowser relay /ui/ static shell.

Adapted from F12 /tmp/opencode/f12-stress/smoke.py and fallback_smoke.py.
Refuses port 19988 and pid 558. Standard library only; never reads or prints tokens.
"""
import argparse
import hashlib
import http.client
import json
import pathlib
import re
import socket
import sys

HOST = "127.0.0.1"
CSP = (
    "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' blob:; "
    "connect-src 'self' ws://127.0.0.1:*; font-src 'none'; object-src 'none'; "
    "base-uri 'none'; form-action 'none'; frame-ancestors 'none'"
)


def parse_args():
    parser = argparse.ArgumentParser(description="Smoke /ui/ on an isolated relay")
    parser.add_argument("--port", type=int, required=True, help="isolated loopback relay port")
    parser.add_argument("--pid", type=int, default=None, help="expected relay pid from /version")
    parser.add_argument("--ui-dist", dest="ui_dist", default=None, help="optional built ui-dist dir")
    parser.add_argument("--out", default=None, help="optional JSON output path")
    return parser.parse_args()


def main():
    args = parse_args()
    port = args.port
    expected_pid = args.pid
    if port == 19988:
        print("REFUSE: port 19988 is the live relay; use an isolated ephemeral port", file=sys.stderr)
        return 2
    if port <= 0 or port > 65535:
        print(f"REFUSE: invalid port {port}", file=sys.stderr)
        return 2
    if expected_pid == 558:
        print("REFUSE: pid 558 is the live relay; never target it", file=sys.stderr)
        return 2
    if expected_pid is not None and expected_pid <= 1:
        print(f"REFUSE: invalid pid {expected_pid}", file=sys.stderr)
        return 2

    ui_dist = None
    expected_index = None
    if args.ui_dist:
        ui_dist = pathlib.Path(args.ui_dist).resolve()
        index_path = ui_dist / "index.html"
        if not index_path.is_file():
            print(f"ERROR: ui-dist index.html missing at {index_path}", file=sys.stderr)
            return 2
        expected_index = index_path.read_bytes()

    def req(method, path, headers=None, body=None):
        conn = http.client.HTTPConnection(HOST, port, timeout=5)
        h = {"Host": f"{HOST}:{port}"}
        if headers:
            h.update(headers)
        try:
            conn.request(method, path, body=body, headers=h)
            resp = conn.getresponse()
            data = resp.read()
            hdrs = {k.lower(): v for k, v in resp.getheaders()}
            return resp.status, hdrs, data
        finally:
            conn.close()

    def raw_status(request_bytes):
        sock = socket.create_connection((HOST, port), timeout=5)
        sock.sendall(request_bytes)
        data = b""
        try:
            while b"\r\n" not in data and len(data) < 4096:
                chunk = sock.recv(512)
                if not chunk:
                    break
                data += chunk
        finally:
            sock.close()
        line = data.split(b"\r\n", 1)[0].decode("latin1", "replace").strip()
        parts = line.split()
        return int(parts[1]) if len(parts) >= 2 and parts[1].isdigit() else None

    # Fail closed before issuing load: the relay on this port must be our isolated pid.
    try:
        st, hdr, body = req("GET", "/version")
        version_probe = json.loads(body)
    except Exception as exc:  # noqa: BLE001 - report any probe failure as smoke failure
        print(f"ERROR: /version unreachable on port {port}: {exc}", file=sys.stderr)
        return 1
    if st != 200 or not isinstance(version_probe, dict):
        print(f"ERROR: /version returned {st}", file=sys.stderr)
        return 1
    if expected_pid is not None and version_probe.get("pid") != expected_pid:
        print(
            f"REFUSE: /version pid {version_probe.get('pid')} != expected {expected_pid}",
            file=sys.stderr,
        )
        return 2
    if version_probe.get("pid") == 558:
        print("REFUSE: relay pid is 558 (live)", file=sys.stderr)
        return 2

    checks = []

    def check(name, cond, detail=""):
        checks.append({"name": name, "ok": bool(cond), "detail": str(detail) if detail else ""})
        print(("PASS " if cond else "FAIL ") + name + ((" :: " + str(detail)) if detail and not cond else ""))

    def ui_headers(h, ctx):
        check(f"{ctx}: CSP exact", h.get("content-security-policy") == CSP, repr(h.get("content-security-policy")))
        check(f"{ctx}: nosniff", h.get("x-content-type-options") == "nosniff", repr(h.get("x-content-type-options")))
        check(f"{ctx}: no-referrer", h.get("referrer-policy") == "no-referrer", repr(h.get("referrer-policy")))
        check(f"{ctx}: no Set-Cookie", "set-cookie" not in h, repr(h.get("set-cookie")))
        check(f"{ctx}: no Content-Encoding", "content-encoding" not in h, repr(h.get("content-encoding")))
        check(f"{ctx}: no Vary", "vary" not in h, repr(h.get("vary")))

    # /ui 308
    st, h, b = req("GET", "/ui")
    check("/ui 308", st == 308, str(st))
    check("/ui Location /ui/", h.get("location") == "/ui/", repr(h.get("location")))
    check("/ui empty body", b == b"", repr(b[:60]))
    ui_headers(h, "/ui")

    # /ui/ 200
    st, h, b = req("GET", "/ui/", {"Accept-Encoding": "gzip"})
    check("/ui/ 200", st == 200, str(st))
    check("/ui/ content-type", h.get("content-type") == "text/html; charset=utf-8", repr(h.get("content-type")))
    check("/ui/ cache-control no-cache", h.get("cache-control") == "no-cache", repr(h.get("cache-control")))
    etag = h.get("etag", "")
    check(
        "/ui/ strong 64hex ETag",
        etag.startswith('"') and etag.endswith('"') and len(etag) == 66 and all(c in "0123456789abcdef" for c in etag[1:-1]),
        repr(etag),
    )
    check("/ui/ Content-Length matches body", h.get("content-length") == str(len(b)), f"{h.get('content-length')} vs {len(b)}")
    ui_headers(h, "/ui/")
    check("/ui/ ETag sha256 of body", etag == '"' + hashlib.sha256(b).hexdigest() + '"', f"{etag} vs sha256")
    index_bytes = b

    if expected_index is not None:
        check("/ui/ bytes match ui-dist/index.html", index_bytes == expected_index, f"{len(index_bytes)} vs {len(expected_index)}")
        check("/ui/ built shell (not fallback)", b'data-ui-fallback="1"' not in index_bytes)
    mode = "fallback" if b'data-ui-fallback="1"' in index_bytes else "built"
    if mode == "fallback":
        check("/ui/ fallback tells how to build UI", b"bun run build:ui" in index_bytes)
    else:
        check("/ui/ built shell (not fallback)", b'data-ui-fallback="1"' not in index_bytes)

    # /ui/index.html same
    st, h2, b2 = req("GET", "/ui/index.html")
    check(
        "/ui/index.html 200 same bytes/etag",
        st == 200 and b2 == index_bytes and h2.get("etag") == etag and h2.get("cache-control") == "no-cache",
        f"{st}",
    )

    # Assets (built mode) or fallback marker (fallback mode)
    asset_bodies = {}
    assets = []
    if mode == "built":
        assets = sorted(set(re.findall(rb"/ui/assets/[A-Za-z0-9._/-]+", index_bytes)))
        assets = [a.decode() for a in assets]
        check("index references assets", len(assets) >= 2, repr(assets))
        for path in assets:
            st, h, b = req("GET", path)
            asset_bodies[path] = b
            check(f"asset {path} 200", st == 200, str(st))
            check(f"asset {path} immutable", h.get("cache-control") == "public, max-age=31536000, immutable", repr(h.get("cache-control")))
            et = h.get("etag", "")
            check(f"asset {path} ETag sha256", et == '"' + hashlib.sha256(b).hexdigest() + '"', repr(et))
            check(f"asset {path} Content-Length", h.get("content-length") == str(len(b)), f"{h.get('content-length')} vs {len(b)}")
            if ui_dist is not None:
                disk = ui_dist / path.removeprefix("/ui/")
                check(f"asset {path} matches ui-dist", disk.is_file() and b == disk.read_bytes(), str(disk))
            ui_headers(h, f"asset {path}")
            for inm in [et, "W/" + et, "*", '"junk", ' + et]:
                st, h304, b304 = req("GET", path, {"If-None-Match": inm})
                check(f"asset {path} 304 ({inm[:12]})", st == 304 and b304 == b"" and h304.get("etag") == et, f"{st} {len(b304)}")
                ui_headers(h304, f"asset {path} 304")
            st, h304, _ = req("GET", path, {"If-None-Match": et})
            check(f"asset {path} 304 immutable", h304.get("cache-control") == "public, max-age=31536000, immutable", repr(h304.get("cache-control")))
            check(f"asset {path} 304 no content-length", "content-length" not in h304)
            st, h200, b200 = req("GET", path, {"If-None-Match": '"stale-tag"'})
            check(f"asset {path} stale ETag 200 full", st == 200 and b200 == b, str(st))

    # If-None-Match 304 on /ui/
    for inm in [etag, "W/" + etag, "*", '"junk", ' + etag]:
        st, h304, b304 = req("GET", "/ui/", {"If-None-Match": inm})
        check(
            f"/ui/ 304 ({inm[:12]})",
            st == 304 and b304 == b"" and h304.get("etag") == etag and h304.get("cache-control") == "no-cache",
            f"{st}",
        )
        check(f"/ui/ 304 ({inm[:12]}) no content-length", "content-length" not in h304)
        ui_headers(h304, f"/ui/ 304 {inm[:12]}")
    st, h200, b200 = req("GET", "/ui/", {"If-None-Match": '"stale-tag"'})
    check("/ui/ stale ETag 200 full", st == 200 and b200 == index_bytes and h200.get("etag") == etag, str(st))

    # HEAD /ui/
    st, hh, bh = req("HEAD", "/ui/")
    check("HEAD /ui/ 200 no body", st == 200 and bh == b"", f"{st} {len(bh)}")
    check("HEAD /ui/ Content-Length == GET body len", hh.get("content-length") == str(len(index_bytes)), repr(hh.get("content-length")))
    for name in ["content-type", "cache-control", "etag", "content-security-policy", "x-content-type-options", "referrer-policy"]:
        check(f"HEAD /ui/ header {name} matches GET", hh.get(name) == h2.get(name), f"{hh.get(name)!r} vs {h2.get(name)!r}")
    ui_headers(hh, "HEAD /ui/")
    st, hh, bh = req("HEAD", "/ui")
    check("HEAD /ui 308 empty", st == 308 and bh == b"" and hh.get("location") == "/ui/", f"{st}")
    if assets:
        st, hh, bh = req("HEAD", assets[0])
        check(
            "HEAD asset 200 empty same CL",
            st == 200 and bh == b"" and hh.get("content-length") == str(len(asset_bodies.get(assets[0], b""))),
            str(st),
        )
        ui_headers(hh, "HEAD asset")

    # misses JSON 404 no SPA fallback
    for path in [
        "/ui/miss",
        "/ui/assets/nope.js",
        "/ui/ui-build.json",
        "/ui/../Cargo.toml",
        "/ui/%2e%2e/Cargo.toml",
        "/ui/index.html/",
    ]:
        st, h, b = req("GET", path)
        check(
            f"miss {path} JSON 404",
            st == 404
            and h.get("content-type") == "application/json"
            and h.get("cache-control") == "no-store"
            and json.loads(b) == {"error": "Not found", "code": "not-found"},
            f"{st} {h.get('content-type')} {b[:80]!r}",
        )
        ui_headers(h, f"miss {path}")

    # POST /ui 401 no token
    for path in ["/ui", "/ui/", "/ui/assets/x.js"]:
        st, h, b = req("POST", path, body=b"")
        check(f"POST {path} 401 no token", st == 401 and json.loads(b).get("code") == "unauthorized", f"{st} {b[:80]!r}")

    # /version JSON unchanged and /
    for path in ["/version", "/version/", "/"]:
        st, h, b = req("GET", path)
        j = json.loads(b)
        check(
            f"{path} 200 JSON version",
            st == 200
            and h.get("content-type") == "application/json"
            and isinstance(j.get("version"), str)
            and len(j.get("version", "")) > 0
            and "extensionProtocol" in j,
            f"{st} {h.get('content-type')} {b[:100]!r}",
        )
        check(f"{path} no Set-Cookie/Content-Encoding", "set-cookie" not in h and "content-encoding" not in h)
        if expected_pid is not None:
            check(f"{path} pid matches isolated relay", j.get("pid") == expected_pid, f"{j.get('pid')} vs {expected_pid}")

    # /tools 401, /Uix 401
    st, h, b = req("GET", "/tools")
    check("/tools 401", st == 401 and json.loads(b).get("code") == "unauthorized", f"{st} {b[:80]!r}")
    st, h, b = req("GET", "/Uix")
    check("/Uix 401", st == 401, str(st))

    # Host/Fetch-Site gates
    st, h, b = req("GET", "/ui/", {"Sec-Fetch-Site": "cross-site"})
    check("/ui/ cross-site 403", st == 403, str(st))
    st, h, b = req("GET", "/ui/", {"Sec-Fetch-Site": "same-origin"})
    check("/ui/ same-origin 200", st == 200, str(st))
    st, h, b = req("GET", "/ui/", {"Sec-Fetch-Site": "none"})
    check("/ui/ fetch-site none 200", st == 200, str(st))
    st, h, b = req("GET", "/ui/", {"Host": "evil.example"})
    check("Host evil.example 403", st == 403, str(st))
    st, h, b = req("GET", "/ui/", {"Host": f"127.0.0.1:1"})
    check("Host wrong port 403", st == 403, str(st))
    st, h, b = req("GET", "/ui/", {"Host": f"localhost:{port}"})
    check("Host localhost allowed 200", st == 200, str(st))
    status = raw_status(b"GET /ui/ HTTP/1.0\r\n\r\n")
    check("missing Host rejected", status in (400, 403), f"status={status}")

    # Empty-state and no-data-bearing assertions on the served shell/assets
    if mode == "built":
        html = index_bytes
        check("html: empty state copy", b"Nothing waiting for you." in html)
        check("html: static example copy", "Example only — static, not live".encode() in html)
        check("html: blind fill count copy", b"[hidden: N characters]" in html)
        check("html: fictional vault refs copy", b"vault://browser/example/" in html)
        check("html: no live data notice", b"no live data" in html.lower())
        check("html: no forms", b"<form" not in html.lower())
        for tag in [b"<input", b"<textarea", b"<iframe", b"<embed", b"<object"]:
            check(f"html: no {tag.decode()[1:]}", tag not in html.lower())
        check("html: no javascript: URLs", b"javascript:" not in html.lower())
        check("html: no inline event handlers", re.search(rb"\son[a-z]+\s*=", html, re.IGNORECASE) is None)
        script_tags = re.findall(rb"<script\b[^>]*>", html, re.IGNORECASE)
        check("html: scripts are external src only", len(script_tags) >= 1 and all(b"src=" in t.lower() for t in script_tags), repr(script_tags))
        check("html: no external resource attrs", re.search(rb"(?:src|href)\s*=\s*[\"']?https?://", html, re.IGNORECASE) is None)
        refs = re.findall(rb"vault://[^\s<\"']+", html)
        check("html: only fictional vault refs", all(r.startswith(b"vault://browser/example/") for r in refs), repr(refs[:5]))
        js_blob = b"".join(v for k, v in asset_bodies.items() if k.endswith(".js"))
        check("js: assets present", len(js_blob) > 0)
        for forbidden in [
            b"fetch(",
            b"WebSocket",
            b"EventSource",
            b"sendBeacon",
            b"localStorage",
            b"sessionStorage",
            b"indexedDB",
            b"document.cookie",
            b"serviceWorker",
            b"setInterval",
            b"setTimeout",
            b"XMLHttpRequest",
        ]:
            check(f"js: no {forbidden.decode()}", forbidden not in js_blob)
        css_blob = b"".join(v for k, v in asset_bodies.items() if k.endswith(".css"))
        check("css: assets present", len(css_blob) > 0)
        check("css: no external imports", b"@import" not in css_blob and b"url(http" not in css_blob and b"url(//" not in css_blob)
        check("css: no data URLs", b"url(data:" not in css_blob)
    else:
        check("fallback: static notice", b"static" in index_bytes.lower())
        check("fallback: no forms", b"<form" not in index_bytes.lower())
        check("fallback: no javascript: URLs", b"javascript:" not in index_bytes.lower())
        check("fallback: no inline event handlers", re.search(rb"\son[a-z]+\s*=", index_bytes, re.IGNORECASE) is None)

    failed = [c for c in checks if not c["ok"]]
    result = {
        "port": port,
        "pid": expected_pid,
        "ui_dist": str(ui_dist) if ui_dist is not None else None,
        "mode": mode,
        "ok": len(failed) == 0,
        "total": len(checks),
        "passed": len(checks) - len(failed),
        "failed": len(failed),
        "checks": checks,
    }
    if args.out:
        pathlib.Path(args.out).write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    print(f"SUMMARY total={result['total']} passed={result['passed']} failed={result['failed']}")
    return 0 if result["ok"] else 1


if __name__ == "__main__":
    sys.exit(main())
