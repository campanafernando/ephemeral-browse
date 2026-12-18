#!/usr/bin/env python3
"""Isolated, non-secret check for Rowser's universal MCP harness + API-key auth path.

Starts a throwaway `rowser serve` relay on an ephemeral loopback port (never 19988) with all
state under a temp root under /tmp/opencode/f13-e8-*, reads that temp root's relay-token
without ever printing it, and verifies:

- unauthenticated `/version` works and reports protocol v3;
- `/tools` without a Bearer header, or with a wrong Bearer token, answers 401;
- one install-wide Bearer token serves multiple independent harness clients concurrently
  (`opencode` plain surface; `claude-code` with explicit `--tools plain`; `claude-code`
  default execute surface);
- two concurrent `rowser mcp serve` stdio sessions with different client names can list
  tools against the same isolated relay (`opencode` default plain; `claude-code --tools plain`);
- clean SIGTERM, port closed, no Chrome launched, no zombies added, live relay :19988 pid 558
  untouched when present.

The token value is only held in memory and sent in the Authorization header. Standard library
only. No browser, no live config/profile, no port 19988, no files outside the temp root.
"""

from __future__ import annotations

import argparse
import concurrent.futures
import http.client
import json
import os
import select
import shutil
import signal
import socket
import stat
import subprocess
import sys
import tempfile
import time

DEFAULT_BINARY = "/tmp/opencode/target-f12-stress/release/rowser"
LIVE_PORT = 19988
LIVE_PID = 558


def pick_ephemeral_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
    if port == LIVE_PORT:
        raise RuntimeError("ephemeral port collided with the live relay port 19988")
    return port


def http_request(port: int, method: str, path: str, headers: dict[str, str] | None = None, body: bytes | None = None, timeout: float = 5.0):
    conn = http.client.HTTPConnection("127.0.0.1", port, timeout=timeout)
    try:
        conn.request(method, path, body=body, headers=headers or {})
        response = conn.getresponse()
        raw = response.read()
        return response.status, {k.lower(): v for k, v in response.getheaders()}, raw
    finally:
        conn.close()


def proc_exists(pid: int) -> bool:
    return os.path.exists(f"/proc/{pid}")


def chrome_count() -> int:
    count = 0
    for name in os.listdir("/proc"):
        if not name.isdigit():
            continue
        try:
            with open(f"/proc/{name}/comm", "r", encoding="utf-8", errors="replace") as handle:
                comm = handle.read().strip().lower()
        except OSError:
            continue
        if comm.startswith(("chrome", "chromium", "google-chrome")):
            count += 1
    return count


def zombie_count() -> int:
    count = 0
    for name in os.listdir("/proc"):
        if not name.isdigit():
            continue
        try:
            with open(f"/proc/{name}/stat", "r", encoding="utf-8", errors="replace") as handle:
                data = handle.read()
        except OSError:
            continue
        end = data.rfind(")")
        if end == -1:
            continue
        fields = data[end + 2 :].split()
        if fields and fields[0] == "Z":
            count += 1
    return count


def base_env(root: str, port: int) -> dict[str, str]:
    return {
        "PATH": os.environ.get("PATH", "/usr/bin:/bin"),
        "HOME": os.path.join(root, "home"),
        "USERPROFILE": os.path.join(root, "home"),
        "XDG_CONFIG_HOME": os.path.join(root, "config"),
        "XDG_DATA_HOME": os.path.join(root, "data"),
        "XDG_STATE_HOME": os.path.join(root, "state"),
        "XDG_CACHE_HOME": os.path.join(root, "cache"),
        "OPENCODE_BROWSER_HOME": os.path.join(root, "browse"),
        "OPENCODE_BROWSER_PORT": str(port),
        "OPENCODE_BROWSER_AUTO_UPDATE": "off",
        "OPENCODE_BROWSER_UPDATE_CHECK": "0",
        "LANG": "C.UTF-8",
    }


def wait_for_version(port: int, proc: subprocess.Popen, timeout: float = 15.0) -> dict:
    deadline = time.monotonic() + timeout
    last_error = "no response"
    while time.monotonic() < deadline:
        if proc.poll() is not None:
            raise RuntimeError(f"isolated relay exited early with code {proc.returncode}")
        try:
            status, _, raw = http_request(port, "GET", "/version", timeout=1.0)
            if status == 200:
                value = json.loads(raw)
                if isinstance(value, dict):
                    return value
            last_error = f"status {status}"
        except (OSError, http.client.HTTPException, json.JSONDecodeError) as error:
            last_error = type(error).__name__
        time.sleep(0.05)
    raise RuntimeError(f"isolated relay did not answer /version in {timeout:.1f}s ({last_error})")


def wait_for_token(path: str, timeout: float = 10.0) -> str:
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        try:
            with open(path, "r", encoding="utf-8") as handle:
                token = handle.read().strip()
            if len(token) == 43 and all(ch.isalnum() or ch in "_-" for ch in token):
                return token
        except OSError:
            pass
        time.sleep(0.05)
    raise RuntimeError("isolated relay-token was not created or has an unexpected shape")


def bearer(token: str) -> str:
    return f"Bearer {token}"


def tool_names(port: int, token: str, client: str | None = None, requested: str | None = None) -> list[str]:
    headers = {"Authorization": bearer(token)}
    if client is not None:
        headers["OpenCode-Browser-Client"] = client
    if requested is not None:
        headers["OpenCode-Browser-Tools"] = requested
    status, _, raw = http_request(port, "GET", "/tools", headers=headers)
    if status != 200:
        raise RuntimeError(f"/tools for client={client!r} returned {status}")
    specs = json.loads(raw)
    if not isinstance(specs, list):
        raise RuntimeError("/tools did not return a JSON list")
    return [spec["name"] for spec in specs if isinstance(spec, dict) and isinstance(spec.get("name"), str)]


def read_mcp_line(proc: subprocess.Popen, timeout: float) -> dict:
    assert proc.stdout is not None
    deadline = time.monotonic() + timeout
    while True:
        remaining = deadline - time.monotonic()
        if remaining <= 0:
            raise RuntimeError("timed out waiting for MCP stdio answer")
        ready, _, _ = select.select([proc.stdout], [], [], remaining)
        if not ready:
            continue
        line = proc.stdout.readline()
        if line == "":
            raise RuntimeError(f"MCP stdio process ended early (code {proc.poll()})")
        line = line.strip()
        if line:
            return json.loads(line)


def stop_process(proc: subprocess.Popen, timeout: float = 5.0) -> int | None:
    if proc.stdin is not None:
        try:
            proc.stdin.close()
        except OSError:
            pass
    if proc.poll() is None:
        try:
            proc.terminate()
        except OSError:
            pass
    try:
        return proc.wait(timeout=timeout)
    except subprocess.TimeoutExpired:
        try:
            proc.kill()
        except OSError:
            pass
        return proc.wait(timeout=timeout)


def mcp_session(binary: str, env: dict[str, str], root: str, label: str, client_name: str, extra_args: list[str], timeout: float = 15.0) -> list[str]:
    stderr_path = os.path.join(root, f"mcp-{label}.stderr.log")
    with open(stderr_path, "wb") as stderr_file:
        proc = subprocess.Popen(
            [binary, "mcp", "serve", *extra_args],
            env=env,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=stderr_file,
            text=True,
            bufsize=1,
        )
    try:
        assert proc.stdin is not None and proc.stdout is not None
        initialize = {
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {"protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": {"name": client_name, "version": "check_local"}},
        }
        proc.stdin.write(json.dumps(initialize) + "\n")
        proc.stdin.flush()
        init_answer = read_mcp_line(proc, timeout)
        if init_answer.get("id") != 1 or "result" not in init_answer:
            raise RuntimeError(f"MCP session {label} initialize failed: {init_answer}")
        if init_answer["result"].get("serverInfo", {}).get("name") != "browse":
            raise RuntimeError(f"MCP session {label} did not report server name browse")

        list_request = {"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}}
        proc.stdin.write(json.dumps(list_request) + "\n")
        proc.stdin.flush()
        list_answer = read_mcp_line(proc, timeout)
        if list_answer.get("id") != 2 or "result" not in list_answer:
            raise RuntimeError(f"MCP session {label} tools/list failed: {list_answer}")
        tools = list_answer["result"].get("tools")
        if not isinstance(tools, list):
            raise RuntimeError(f"MCP session {label} tools/list returned no tools array")
        names = [tool["name"] for tool in tools if isinstance(tool, dict) and isinstance(tool.get("name"), str)]
        return names
    finally:
        stop_process(proc)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default=DEFAULT_BINARY, help="rowser binary (default: F12 release binary)")
    parser.add_argument("--timeout", type=float, default=20.0, help="per-step timeout seconds")
    args = parser.parse_args()

    binary = os.path.abspath(args.binary)
    if not os.path.isfile(binary) or not os.access(binary, os.X_OK):
        print(f"error: binary not executable: {binary}", file=sys.stderr)
        return 2

    root_parent = "/tmp/opencode"
    if not os.path.isdir(root_parent):
        print(f"error: expected pre-created dir {root_parent}", file=sys.stderr)
        return 2

    summary: dict = {"ok": False, "binary": binary, "token_logged": False}
    pid_558_before = proc_exists(LIVE_PID)
    chrome_before = chrome_count()
    zombies_before = zombie_count()
    summary["hygiene_before"] = {
        "pid_558_alive": pid_558_before,
        "chrome_processes": chrome_before,
        "zombies": zombies_before,
    }
    root = tempfile.mkdtemp(prefix="f13-e8-harness-check.", dir=root_parent)
    relay_proc: subprocess.Popen | None = None
    relay_port = None
    mcp_results: list[tuple[str, list[str]]] = []
    try:
        for sub in ("home", "config", "data", "state", "cache", "browse"):
            os.makedirs(os.path.join(root, sub), mode=0o700, exist_ok=True)
        relay_port = pick_ephemeral_port()
        if relay_port == LIVE_PORT:
            raise RuntimeError("refusing the live relay port 19988")
        summary["port"] = relay_port
        env = base_env(root, relay_port)

        relay_log = os.path.join(root, "relay.log")
        with open(relay_log, "wb") as log_file:
            relay_proc = subprocess.Popen(
                [binary, "serve"],
                env=env,
                stdin=subprocess.DEVNULL,
                stdout=log_file,
                stderr=log_file,
                start_new_session=True,
            )

        version = wait_for_version(relay_port, relay_proc, timeout=args.timeout)
        compatibility = version.get("extensionProtocol") or {}
        if version.get("runtime") != "rust":
            raise RuntimeError("isolated relay /version did not report runtime rust")
        if compatibility.get("version") != 3 or compatibility.get("min") != 3:
            raise RuntimeError("isolated relay /version did not report extension protocol v3")
        if "pairing" not in version:
            raise RuntimeError("isolated relay /version did not report pairing")
        summary["version"] = {
            "runtime": version.get("runtime"),
            "extensionProtocol": {"min": compatibility.get("min"), "version": compatibility.get("version")},
            "pairing_present": True,
            "managed": version.get("managed"),
        }

        token_path = os.path.join(root, "browse", "relay-token")
        token = wait_for_token(token_path, timeout=args.timeout)
        mode = stat.S_IMODE(os.stat(token_path).st_mode)
        if mode != 0o600:
            raise RuntimeError(f"isolated relay-token mode is {mode:o}, expected 600")
        summary["relay_token_mode_600"] = True

        status, _, body = http_request(relay_port, "GET", "/tools")
        summary["unauthenticated_tools"] = {"status": status, "code": json.loads(body).get("code") if body else None}
        if status != 401:
            raise RuntimeError(f"unauthenticated /tools returned {status}, expected 401")

        status, _, body = http_request(relay_port, "GET", "/tools", headers={"Authorization": "Bearer invalid"})
        summary["wrong_token_tools"] = {"status": status}
        if status != 401:
            raise RuntimeError(f"/tools with a wrong Bearer returned {status}, expected 401")

        all_names = tool_names(relay_port, token)
        opencode_names = tool_names(relay_port, token, client="opencode")
        explicit_names = tool_names(relay_port, token, client="claude-code", requested="plain")
        other_names = tool_names(relay_port, token, client="claude-code")
        rowser_names = ["spawn_raptor", "destroy_raptor", "ax_snapshot", "act", "hunt", "human_control", "vault_totp"]
        counts = {
            "all": len(all_names),
            "opencode_plain": len(opencode_names),
            "explicit_plain_other_client": len(explicit_names),
            "default_other_client_execute": len(other_names),
        }
        summary["tool_counts"] = counts
        summary["surface_checks"] = {
            "all_includes_execute": "execute" in all_names,
            "opencode_plain_excludes_execute": "execute" not in opencode_names,
            "explicit_plain_matches_opencode": explicit_names == opencode_names,
            "rowse_tools_in_plain": all(name in opencode_names for name in rowser_names),
            "other_default_execute_names": sorted(other_names),
        }
        if not (counts["all"] == 46 and counts["opencode_plain"] == 45 and counts["explicit_plain_other_client"] == 45 and counts["default_other_client_execute"] == 6):
            raise RuntimeError(f"unexpected tool counts for isolated F12/Rowser default profile: {counts}")
        if explicit_names != opencode_names:
            raise RuntimeError("explicit --tools plain surface differs from OpenCode default plain surface")
        if not all(name in opencode_names for name in rowser_names):
            raise RuntimeError("Rowser tools missing from the plain surface")

        # Concurrent independent authenticated harness clients (2 identities, 24 requests, 4 workers).
        jobs = [("opencode", None)] * 12 + [("claude-code", "plain")] * 12
        failures = 0

        def one_client(job: tuple[str, str | None]) -> bool:
            client, requested = job
            names = tool_names(relay_port, token, client=client, requested=requested)
            return len(names) == 45 and "execute" not in names

        with concurrent.futures.ThreadPoolExecutor(max_workers=4) as pool:
            for ok in pool.map(one_client, jobs):
                if not ok:
                    failures += 1
        summary["concurrent_api_clients"] = {"requests": len(jobs), "workers": 4, "failures": failures, "identities": ["opencode", "claude-code+--tools plain"]}
        if failures:
            raise RuntimeError(f"{failures} concurrent authenticated /tools requests failed")

        # Two concurrent MCP stdio harness connections against the same isolated relay.
        with concurrent.futures.ThreadPoolExecutor(max_workers=2) as pool:
            futures = [
                ("opencode-default-plain", pool.submit(mcp_session, binary, env, root, "opencode", "opencode", [], args.timeout)),
                ("claude-code-explicit-plain", pool.submit(mcp_session, binary, env, root, "claude", "claude-code", ["--tools", "plain"], args.timeout)),
            ]
            for label, future in futures:
                mcp_results.append((label, future.result()))
        summary["mcp_stdio_sessions"] = []
        for label, names in mcp_results:
            summary["mcp_stdio_sessions"].append(
                {
                    "label": label,
                    "count": len(names),
                    "matches_http_plain": names == opencode_names,
                    "excludes_execute": "execute" not in names,
                }
            )
            if len(names) != 45 or "execute" in names or names != opencode_names:
                raise RuntimeError(f"MCP stdio session {label} did not match the plain surface")

        # Clean shutdown of the isolated relay only.
        assert relay_proc is not None
        try:
            os.killpg(relay_proc.pid, signal.SIGTERM)
        except ProcessLookupError:
            pass
        try:
            exit_code = relay_proc.wait(timeout=10.0)
        except subprocess.TimeoutExpired:
            try:
                os.killpg(relay_proc.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            exit_code = relay_proc.wait(timeout=5.0)
        relay_proc = None
        deadline = time.monotonic() + 5.0
        port_closed = False
        while time.monotonic() < deadline:
            try:
                with socket.create_connection(("127.0.0.1", relay_port), timeout=0.3):
                    pass
            except OSError:
                port_closed = True
                break
            time.sleep(0.05)
        summary["cleanup"] = {"relay_sigterm_exit": exit_code, "port_closed": port_closed}
        if not port_closed:
            raise RuntimeError("isolated relay port stayed open after SIGTERM")

        pid_558_after = proc_exists(LIVE_PID)
        chrome_after = chrome_count()
        zombies_after = zombie_count()
        summary["hygiene_after"] = {
            "pid_558_alive": pid_558_after,
            "chrome_processes": chrome_after,
            "zombies": zombies_after,
        }
        if pid_558_before and not pid_558_after:
            raise RuntimeError("live relay pid 558 disappeared during the isolated check")
        if chrome_after != chrome_before:
            raise RuntimeError(f"Chrome process count changed: {chrome_before} -> {chrome_after}")
        if zombies_after > zombies_before:
            raise RuntimeError(f"zombie count grew: {zombies_before} -> {zombies_after}")
        summary["ok"] = True
    except Exception as error:  # noqa: BLE001 - local check prints a short reason, never secrets
        summary["error"] = f"{type(error).__name__}: {error}"
        return_code = 1
    else:
        return_code = 0
    finally:
        if relay_proc is not None:
            try:
                os.killpg(relay_proc.pid, signal.SIGTERM)
            except OSError:
                pass
            try:
                relay_proc.wait(timeout=5.0)
            except subprocess.TimeoutExpired:
                try:
                    os.killpg(relay_proc.pid, signal.SIGKILL)
                except OSError:
                    pass
                try:
                    relay_proc.wait(timeout=5.0)
                except subprocess.TimeoutExpired:
                    pass
        shutil.rmtree(root, ignore_errors=True)
        summary["temp_root_removed"] = not os.path.exists(root)

    print(json.dumps(summary, indent=2, sort_keys=True))
    return return_code


if __name__ == "__main__":
    sys.exit(main())
