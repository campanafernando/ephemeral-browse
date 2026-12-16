#!/usr/bin/env python3
"""Drive the CEF content-host spike over its JSONL protocol and record evidence.

Starts a loopback HTTP fixture, spawns the host, performs the HostOp sequence
(hello/wrong-protocol, open_tab, navigate, reads, tabs, act, ax_snapshot
unsupported, unknown-tab and malformed errors, close_tab, shutdown), samples
the CEF process tree (PIDs, RSS), and writes a JSON summary.

Usage:
  smoke.py --host <binary> --resources <dir> --locales <dir> --cache <dir>
           --log <cef.log> --out <summary.json> [--flag <chromium flag> ...]
"""
import argparse
import json
import os
import select
import subprocess
import sys
import threading
import time
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer

HERE = os.path.dirname(os.path.abspath(__file__))
FIXTURE = os.path.join(HERE, "fixture")


class FixtureHandler(SimpleHTTPRequestHandler):
    def __init__(self, *args, **kwargs):
        super().__init__(*args, directory=FIXTURE, **kwargs)

    def log_message(self, *args):
        pass


def start_fixture():
    server = ThreadingHTTPServer(("127.0.0.1", 0), FixtureHandler)
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    return server


def descendants(root_pid):
    """Return {pid: ppid} for root and all its descendants."""
    children = {}
    for entry in os.listdir("/proc"):
        if not entry.isdigit():
            continue
        try:
            with open(f"/proc/{entry}/stat", "r", encoding="ascii", errors="replace") as handle:
                fields = handle.read().split()
            children[int(entry)] = int(fields[3])
        except (OSError, IndexError, ValueError):
            continue
    tree = {root_pid: 0}
    changed = True
    while changed:
        changed = False
        for pid, ppid in children.items():
            if pid not in tree and ppid in tree:
                tree[pid] = ppid
                changed = True
    return tree


def rss_kb(pid):
    try:
        with open(f"/proc/{pid}/status", "r", encoding="ascii", errors="replace") as handle:
            for line in handle:
                if line.startswith("VmRSS:"):
                    return int(line.split()[1])
    except OSError:
        pass
    return 0


def comm(pid):
    try:
        with open(f"/proc/{pid}/comm", "r", encoding="ascii", errors="replace") as handle:
            return handle.read().strip()
    except OSError:
        return "?"


def sample_tree(root_pid):
    tree = descendants(root_pid)
    procs = []
    for pid in sorted(tree):
        procs.append({"pid": pid, "ppid": tree[pid], "comm": comm(pid), "rss_kb": rss_kb(pid)})
    return {"processes": procs, "count": len(procs), "rss_total_kb": sum(p["rss_kb"] for p in procs)}


class Host:
    def __init__(self, argv, stderr_path):
        self.stderr_path = stderr_path
        self.stderr_file = open(stderr_path, "wb")
        self.proc = subprocess.Popen(
            argv,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=self.stderr_file,
        )
        self.next_id = 1
        self.responses = {}

    def request(self, op, timeout=60.0, request_id=None):
        if request_id is None:
            request_id = self.next_id
            self.next_id += 1
        payload = {"id": request_id, **op}
        self.proc.stdin.write((json.dumps(payload) + "\n").encode())
        self.proc.stdin.flush()
        line = self._readline(timeout)
        if line is None:
            raise TimeoutError(f"no answer to {op} within {timeout}s")
        frame = json.loads(line)
        self.responses[request_id] = frame
        return frame

    def raw(self, text, timeout=10.0):
        self.proc.stdin.write(text.encode() + b"\n")
        self.proc.stdin.flush()
        line = self._readline(timeout)
        return json.loads(line) if line else None

    def _readline(self, timeout):
        ready, _, _ = select.select([self.proc.stdout], [], [], timeout)
        if not ready:
            return None
        line = self.proc.stdout.readline()
        if not line:
            return None
        return line.decode(errors="replace").strip()

    def close(self):
        try:
            self.proc.stdin.close()
        except OSError:
            pass


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--host", required=True)
    parser.add_argument("--resources", required=True)
    parser.add_argument("--locales", required=True)
    parser.add_argument("--cache", required=True)
    parser.add_argument("--log", required=True)
    parser.add_argument("--out", required=True)
    parser.add_argument("--flag", action="append", default=[])
    parser.add_argument("--request-timeout", type=float, default=60.0)
    args = parser.parse_args()

    os.makedirs(args.cache, exist_ok=True)
    server = start_fixture()
    url = f"http://127.0.0.1:{server.server_address[1]}/index.html"

    argv = [
        args.host,
        f"--cef-resources={args.resources}",
        f"--cef-locales={args.locales}",
        f"--cef-cache={args.cache}",
        f"--cef-log={args.log}",
    ] + args.flag

    summary = {"host": args.host, "url": url, "argv": argv, "flags": args.flag, "steps": [], "errors": []}
    started = time.time()
    host = Host(argv, os.path.join(os.path.dirname(args.out), "host-stderr.log"))

    def record(name, frame, extra=None):
        step = {"step": name, "frame": frame}
        if extra:
            step.update(extra)
        summary["steps"].append(step)
        return frame

    try:
        # Handshake: a wrong protocol is still answered with this build's version.
        t = time.time()
        record("hello_wrong_protocol", host.request({"op": "hello", "protocol": 2}, args.request_timeout))
        record("hello", host.request({"op": "hello", "protocol": 1}, args.request_timeout))
        summary["startup_hello_s"] = round(time.time() - t, 3)

        opened = record("open_tab", host.request({"op": "open_tab", "url": None}, args.request_timeout))
        tab = opened["result"]["tab"]["tab"]

        record("attach_tab", host.request({"op": "attach_tab", "tab": tab}, args.request_timeout))

        t = time.time()
        record("navigate", host.request({"op": "navigate", "tab": tab, "url": url}, args.request_timeout))
        summary["navigate_s"] = round(time.time() - t, 3)

        record("read_url", host.request({"op": "read", "tab": tab, "query": "Url"}, args.request_timeout))
        record("read_title", host.request({"op": "read", "tab": tab, "query": "Title"}, args.request_timeout))
        record("read_body_text", host.request({"op": "read", "tab": tab, "query": {"Text": {"selector": "body"}}}, args.request_timeout))
        record("read_element_text", host.request({"op": "read", "tab": tab, "query": {"Text": {"selector": "#content"}}}, args.request_timeout))
        record("tabs", host.request({"op": "tabs"}, args.request_timeout))
        record("act_fill", host.request({"op": "act", "tab": tab, "action": {"Fill": {"selector": "#name", "text": "typed by host"}}}, args.request_timeout))
        record("act_click", host.request({"op": "act", "tab": tab, "action": {"Click": {"selector": "#btn"}}}, args.request_timeout))
        time.sleep(0.5)
        record("read_after_click", host.request({"op": "read", "tab": tab, "query": {"Text": {"selector": "#content"}}}, args.request_timeout))
        record("ax_snapshot", host.request({"op": "ax_snapshot", "tab": tab, "options": {"interactive": False, "max_nodes": 200}}, args.request_timeout))
        record("read_unknown_tab", host.request({"op": "read", "tab": 9999, "query": "Title"}, args.request_timeout))
        record("malformed_request", host.raw("{not json", 10.0))
        record("unknown_op", host.request({"op": "does_not_exist"}, args.request_timeout))

        # Tree sample while the browser is alive and the page is loaded.
        summary["tree_loaded"] = sample_tree(host.proc.pid)
        summary["elapsed_to_tree_sample_s"] = round(time.time() - started, 3)

        record("close_tab", host.request({"op": "close_tab", "tab": tab}, args.request_timeout))
        record("tabs_after_close", host.request({"op": "tabs"}, args.request_timeout))
        record("shutdown", host.request({"op": "shutdown"}, args.request_timeout))
        exit_code = host.proc.wait(timeout=30)
        summary["exit_code"] = exit_code
        summary["total_s"] = round(time.time() - started, 3)

        # No CEF child may survive the host (zombies waiting to be reaped by
        # their new parent are not survivors). Children may need a moment to
        # exit after the browser process, so poll for a bounded grace period.
        def own_ancestry():
            # The driver's own command line contains --host <path>; never count
            # it (or the shell/timeout that launched it) as a leftover.
            pids = set()
            pid = os.getpid()
            while pid > 0 and pid not in pids:
                pids.add(pid)
                try:
                    with open(f"/proc/{pid}/stat", "r", encoding="ascii", errors="replace") as handle:
                        pid = int(handle.read().split()[3])
                except (OSError, IndexError, ValueError):
                    break
            return pids

        mine = own_ancestry()

        def scan_leftovers():
            found = []
            for entry in os.listdir("/proc"):
                if not entry.isdigit() or int(entry) in mine:
                    continue
                try:
                    with open(f"/proc/{entry}/stat", "r", encoding="ascii", errors="replace") as handle:
                        state = handle.read().split()[2]
                    with open(f"/proc/{entry}/cmdline", "rb") as handle:
                        cmdline = handle.read()
                except (OSError, IndexError):
                    continue
                if state == "Z":
                    continue
                if args.host.encode() in cmdline:
                    found.append(int(entry))
            return found

        deadline = time.time() + 5.0
        leftovers = scan_leftovers()
        while leftovers and time.time() < deadline:
            time.sleep(0.25)
            leftovers = scan_leftovers()
        summary["leftover_wait_s"] = round(5.0 - max(0.0, deadline - time.time()), 2)
        summary["leftover_host_processes"] = leftovers

        # Assertions over the recorded frames. Answers are nested like the Rust
        # boundary: {"id":N,"result":{"result":"...", ...}}.
        by_step = {step["step"]: step["frame"] for step in summary["steps"]}

        def payload(step):
            frame = by_step.get(step) or {}
            return frame.get("result") or {}

        def error_kind(step):
            return (payload(step).get("error") or {}).get("kind")

        assertions = {
            "hello_protocol_1": payload("hello").get("protocol") == 1,
            "wrong_protocol_answered_1": payload("hello_wrong_protocol").get("protocol") == 1,
            "opened_tab": payload("open_tab").get("result") == "opened",
            "navigated": payload("navigate").get("result") == "navigated",
            "read_url_matches": url in json.dumps(payload("read_url").get("outcome")),
            "title_matches": "CEF Spike Fixture" in json.dumps(payload("read_title").get("outcome")),
            "body_text_matches": "real page text" in json.dumps(payload("read_body_text").get("outcome")),
            "element_text_matches": payload("read_element_text").get("outcome") == {"Text": "real page text"},
            "tabs_lists_one": len(payload("tabs").get("tabs", [])) == 1,
            "click_visible_in_dom": "clicked" in json.dumps(payload("read_after_click").get("outcome")),
            "ax_unsupported": error_kind("ax_snapshot") == "unsupported",
            "unknown_tab_error": error_kind("read_unknown_tab") == "unknown_tab",
            "malformed_error": error_kind("malformed_request") == "malformed",
            "unknown_op_error": error_kind("unknown_op") == "malformed",
            "closed": payload("close_tab").get("result") == "closed",
            "tabs_empty_after_close": payload("tabs_after_close").get("tabs") == [],
            "shutdown": payload("shutdown").get("result") == "shutdown",
            "exit_zero": exit_code == 0,
            "no_leftovers": leftovers == [],
        }
        summary["assertions"] = assertions
        summary["ok"] = all(assertions.values())
        if not summary["ok"]:
            summary["errors"].append("assertions failed: " + ", ".join(k for k, v in assertions.items() if not v))
    except Exception as error:  # noqa: BLE001 - evidence script records the failure
        summary["errors"].append(f"{type(error).__name__}: {error}")
        summary["ok"] = False
        try:
            summary["tree_at_failure"] = sample_tree(host.proc.pid)
        except Exception:  # noqa: BLE001
            pass
        host.proc.kill()
        host.proc.wait()
    finally:
        host.close()
        server.shutdown()
        with open(args.out, "w", encoding="utf-8") as handle:
            json.dump(summary, handle, indent=2, sort_keys=True)
        print(json.dumps({"ok": summary.get("ok"), "out": args.out, "errors": summary.get("errors")}))
    return 0 if summary.get("ok") else 1


if __name__ == "__main__":
    sys.exit(main())
