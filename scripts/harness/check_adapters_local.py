#!/usr/bin/env python3
"""Isolated, non-secret check of Rowser's per-harness agent config adapters.

Runs the existing `rowser install` code path for four harness adapters
(`opencode`, `codex`, `claude`, `gemini`) entirely inside a fresh temporary
HOME/XDG root under the pre-created scratch parent, with:

- a minimal allowlisted environment (no inherited secret-bearing variables);
- synthetic non-secret canary env values passed only to prove they are never
  written into agent configs;
- `--no-open --no-wait --no-modify-path` plus `OPENCODE_BROWSER_AUTOSTART=0`,
  so the agent config files are written but the extension-connect step is
  refused before it can start a relay, pair, or open a browser;
- an ephemeral loopback port for `OPENCODE_BROWSER_PORT` (never 19988);
- no browser, no Chrome, no live config/profile/tokens/secrets, no live relay
  :19988, no network access and no files outside the temp root.

Verifies the config shapes for the four harnesses (each declaring
`--tools plain` explicitly), preservation of unrelated keys, multi-agent
co-existence in one temp root, idempotent re-run, absence of secret material,
read-only `status --json` / `doctor --json` (including the `adapters` block
with each priority adapter's effective surface), cleanup, and hygiene (live
pid 558 alive when present, Chrome count unchanged, no added zombies, no
leftover process referencing the temp root).

Standard library only. The relay token is never read or printed.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import shutil
import socket
import subprocess
import sys
import tempfile
import time
import tomllib

DEFAULT_BINARY = "/tmp/opencode/f13-v-release/rowser"
LIVE_PORT = 19988
LIVE_PID = 558
ROOT_PARENT = "/tmp/opencode"
ROOT_PREFIX = "f14-d-adapters-"
TARGET_AGENTS = ("opencode", "codex", "claude", "gemini")
SYNTHETIC_CANARY = "rowser-adapter-check-synthetic-canary-not-a-secret"
SYNTHETIC_ENV_NAMES = ("OPENAI_API_KEY", "ANTHROPIC_API_KEY", "OPENCODE_API_KEY")
ALLOWED_ENTRY_ENV_KEYS = {"OPENCODE_BROWSER_PORT", "OPENCODE_BROWSER_RUNTIME"}
LIVE_STAT_PATHS = (
    "/root/.config/opencode",
    "/root/.codex",
    "/root/.claude.json",
    "/root/.gemini",
    "/root/.config/browse",
    "/root/.local/share/browse",
    "/root/.local/state/browse",
    "/root/.cache/browse",
)


def pick_ephemeral_port() -> int:
    for _ in range(50):
        with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as sock:
            sock.bind(("127.0.0.1", 0))
            port = sock.getsockname()[1]
        if port != LIVE_PORT:
            return port
    raise RuntimeError("could not pick an ephemeral port other than 19988")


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


def processes_referencing(marker: str) -> int:
    """Count processes whose command line contains `marker` (except ourselves)."""
    me = os.getpid()
    count = 0
    for name in os.listdir("/proc"):
        if not name.isdigit() or int(name) == me:
            continue
        try:
            with open(f"/proc/{name}/cmdline", "rb") as handle:
                cmdline = handle.read()
        except OSError:
            continue
        if marker.encode() in cmdline:
            count += 1
    return count


def path_stat_snapshot() -> dict[str, dict | None]:
    snapshot: dict[str, dict | None] = {}
    for path in LIVE_STAT_PATHS:
        try:
            meta = os.lstat(path)
            snapshot[path] = {
                "mode": meta.st_mode,
                "size": meta.st_size,
                "mtime_ns": meta.st_mtime_ns,
            }
        except OSError:
            snapshot[path] = None
    return snapshot


def base_env(root: str, port: int) -> dict[str, str]:
    env = {
        "PATH": "/usr/bin:/bin",
        "LANG": "C.UTF-8",
        "SHELL": "/bin/sh",
        "HOME": os.path.join(root, "home"),
        "USERPROFILE": os.path.join(root, "home"),
        "XDG_CONFIG_HOME": os.path.join(root, "config"),
        "XDG_DATA_HOME": os.path.join(root, "data"),
        "XDG_STATE_HOME": os.path.join(root, "state"),
        "XDG_CACHE_HOME": os.path.join(root, "cache"),
        "XDG_BIN_HOME": os.path.join(root, "bin"),
        "OPENCODE_BROWSER_HOME": os.path.join(root, "browse"),
        "OPENCODE_BROWSER_PORT": str(port),
        "OPENCODE_BROWSER_AUTOSTART": "0",
        "OPENCODE_BROWSER_AUTO_UPDATE": "off",
        "OPENCODE_BROWSER_UPDATE_CHECK": "0",
    }
    for name in SYNTHETIC_ENV_NAMES:
        env[name] = SYNTHETIC_CANARY
    return env


def run(binary: str, args: list[str], env: dict[str, str], cwd: str, timeout: float = 45.0) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [binary, *args],
        env=env,
        cwd=cwd,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        timeout=timeout,
    )


def tree_files(root: str) -> list[str]:
    found: list[str] = []
    for base, dirs, files in os.walk(root):
        dirs.sort()
        for name in sorted(files):
            found.append(os.path.relpath(os.path.join(base, name), root))
    return found


def sha256_file(path: str) -> str:
    digest = hashlib.sha256()
    with open(path, "rb") as handle:
        for chunk in iter(lambda: handle.read(65536), b""):
            digest.update(chunk)
    return digest.hexdigest()


def entry_env_keys(entry: dict) -> list[str]:
    env = entry.get("env", entry.get("environment"))
    return sorted(env.keys()) if isinstance(env, dict) else []


def assert_no_secret_material(texts: dict[str, str]) -> None:
    for label, text in texts.items():
        if SYNTHETIC_CANARY in text:
            raise RuntimeError(f"synthetic canary env value was written into {label}")
        for name in SYNTHETIC_ENV_NAMES:
            if name in text:
                raise RuntimeError(f"secret-bearing env name {name} was written into {label}")


def validate_opencode(path: str, port: int, expected_entry: str, home: str) -> dict:
    with open(path, "r", encoding="utf-8") as handle:
        config = json.load(handle)
    if config.get("theme") != "adapter-canary-theme":
        raise RuntimeError("opencode: unrelated top-level key was not preserved")
    servers = config["mcp"]["servers"]
    if servers.get("other") != {"type": "local", "command": ["/bin/other", "mcp"]}:
        raise RuntimeError("opencode: unrelated MCP server was not preserved")
    entry = servers["browse"]
    if entry.get("type") != "local":
        raise RuntimeError("opencode: browse entry is not type local")
    command = entry.get("command")
    if not isinstance(command, list) or command != [expected_entry, "mcp", "--tools", "plain"]:
        raise RuntimeError("opencode: browse command is not [temp-binary, mcp, --tools, plain]")
    if entry.get("cwd") != home or not os.path.isabs(entry.get("cwd", "")):
        raise RuntimeError("opencode: browse cwd is not the absolute temp home")
    if entry.get("pool") is not True:
        raise RuntimeError("opencode: browse entry is not pooled")
    env = entry.get("environment", {})
    if env != {"OPENCODE_BROWSER_RUNTIME": "auto-update", "OPENCODE_BROWSER_PORT": str(port)}:
        raise RuntimeError("opencode: environment is not the expected non-secret pair")
    keys = entry_env_keys(entry)
    if not set(keys) <= ALLOWED_ENTRY_ENV_KEYS:
        raise RuntimeError("opencode: unexpected environment keys in browse entry")
    return {
        "config": "config/opencode/opencode.json",
        "shape": "mcp.servers.browse",
        "pooled_local": True,
        "entry_binary_is_temp": True,
        "entry_has_mcp": True,
        "surface": "plain",
        "preserved_other_server": True,
        "env_keys": keys,
    }


def validate_codex(path: str, port: int, expected_entry: str) -> dict:
    with open(path, "rb") as handle:
        config = tomllib.load(handle)
    if config.get("model") != "adapter-canary-model":
        raise RuntimeError("codex: unrelated top-level key was not preserved")
    if "other" not in config.get("mcp_servers", {}):
        raise RuntimeError("codex: unrelated MCP server was not preserved")
    entry = config["mcp_servers"]["browse"]
    if entry.get("command") != expected_entry or entry.get("args") != ["mcp", "--tools", "plain"]:
        raise RuntimeError("codex: browse command/args are not [temp-binary, mcp, --tools, plain]")
    env = entry.get("env", {})
    if env != {"OPENCODE_BROWSER_PORT": str(port)}:
        raise RuntimeError("codex: env is not the expected non-secret port entry")
    keys = entry_env_keys(entry)
    if not set(keys) <= ALLOWED_ENTRY_ENV_KEYS:
        raise RuntimeError("codex: unexpected environment keys in browse entry")
    return {
        "config": "home/.codex/config.toml",
        "shape": "mcp_servers.browse",
        "entry_binary_is_temp": True,
        "entry_has_mcp": True,
        "surface": "plain",
        "preserved_other_server": True,
        "env_keys": keys,
    }


def validate_claude(path: str, port: int, expected_entry: str) -> dict:
    with open(path, "r", encoding="utf-8") as handle:
        config = json.load(handle)
    if config.get("theme") != "adapter-canary-claude":
        raise RuntimeError("claude: unrelated top-level key was not preserved")
    if config.get("mcpServers", {}).get("other") != {"type": "stdio", "command": "/bin/other", "args": ["mcp"]}:
        raise RuntimeError("claude: unrelated MCP server was not preserved")
    entry = config["mcpServers"]["browse"]
    if entry.get("type") != "stdio" or entry.get("command") != expected_entry or entry.get("args") != ["mcp", "--tools", "plain"]:
        raise RuntimeError("claude: browse entry is not stdio [temp-binary, mcp, --tools, plain]")
    env = entry.get("env", {})
    if env != {"OPENCODE_BROWSER_PORT": str(port)}:
        raise RuntimeError("claude: env is not the expected non-secret port entry")
    keys = entry_env_keys(entry)
    if not set(keys) <= ALLOWED_ENTRY_ENV_KEYS:
        raise RuntimeError("claude: unexpected environment keys in browse entry")
    return {
        "config": "home/.claude.json",
        "shape": "mcpServers.browse",
        "entry_binary_is_temp": True,
        "entry_has_mcp": True,
        "surface": "plain",
        "preserved_other_server": True,
        "env_keys": keys,
    }


def validate_gemini(path: str, port: int, expected_entry: str) -> dict:
    with open(path, "r", encoding="utf-8") as handle:
        config = json.load(handle)
    if config.get("theme") != "adapter-canary-gemini":
        raise RuntimeError("gemini: unrelated top-level key was not preserved")
    if config.get("mcpServers", {}).get("other") != {"command": "/bin/other", "args": ["mcp"]}:
        raise RuntimeError("gemini: unrelated MCP server was not preserved")
    entry = config["mcpServers"]["browse"]
    if entry.get("command") != expected_entry or entry.get("args") != ["mcp", "--tools", "plain"]:
        raise RuntimeError("gemini: browse command/args are not [temp-binary, mcp, --tools, plain]")
    env = entry.get("env", {})
    if env != {"OPENCODE_BROWSER_PORT": str(port)}:
        raise RuntimeError("gemini: env is not the expected non-secret port entry")
    keys = entry_env_keys(entry)
    if not set(keys) <= ALLOWED_ENTRY_ENV_KEYS:
        raise RuntimeError("gemini: unexpected environment keys in browse entry")
    return {
        "config": "home/.gemini/settings.json",
        "shape": "mcpServers.browse",
        "entry_binary_is_temp": True,
        "entry_has_mcp": True,
        "surface": "plain",
        "preserved_other_server": True,
        "env_keys": keys,
    }


def seed_configs(root: str) -> list[str]:
    home = os.path.join(root, "home")
    config = os.path.join(root, "config")
    os.makedirs(os.path.join(config, "opencode"), mode=0o700, exist_ok=True)
    os.makedirs(os.path.join(home, ".codex"), mode=0o700, exist_ok=True)
    os.makedirs(os.path.join(home, ".gemini"), mode=0o700, exist_ok=True)
    files = {
        os.path.join(config, "opencode", "opencode.json"): json.dumps(
            {
                "theme": "adapter-canary-theme",
                "mcp": {"servers": {"other": {"type": "local", "command": ["/bin/other", "mcp"]}}},
            }
        )
        + "\n",
        os.path.join(home, ".codex", "config.toml"): (
            "# keep-me-codex\n"
            'model = "adapter-canary-model"\n\n'
            "[mcp_servers.other]\n"
            'command = "/bin/other"\n'
            'args = ["mcp"]\n'
        ),
        os.path.join(home, ".claude.json"): json.dumps(
            {
                "theme": "adapter-canary-claude",
                "mcpServers": {"other": {"type": "stdio", "command": "/bin/other", "args": ["mcp"]}},
            }
        )
        + "\n",
        os.path.join(home, ".gemini", "settings.json"): json.dumps(
            {"theme": "adapter-canary-gemini", "mcpServers": {"other": {"command": "/bin/other", "args": ["mcp"]}}}
        )
        + "\n",
    }
    for path, text in files.items():
        with open(path, "w", encoding="utf-8") as handle:
            handle.write(text)
        os.chmod(path, 0o600)
    return list(files)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--binary", default=DEFAULT_BINARY, help="rowser binary (default: pinned release build)")
    parser.add_argument("--timeout", type=float, default=45.0, help="per-command timeout seconds")
    args = parser.parse_args()

    binary = os.path.abspath(args.binary)
    if not os.path.isfile(binary) or not os.access(binary, os.X_OK):
        print(f"error: binary not executable: {binary}", file=sys.stderr)
        return 2
    if not os.path.isdir(ROOT_PARENT):
        print(f"error: expected pre-created dir {ROOT_PARENT}", file=sys.stderr)
        return 2

    summary: dict = {"ok": False, "binary": binary, "secret_values_logged": False}
    pid_558_before = proc_exists(LIVE_PID)
    chrome_before = chrome_count()
    zombies_before = zombie_count()
    live_stats_before = path_stat_snapshot()
    summary["hygiene_before"] = {
        "pid_558_alive": pid_558_before,
        "chrome_processes": chrome_before,
        "zombies": zombies_before,
    }

    root = tempfile.mkdtemp(prefix=ROOT_PREFIX, dir=ROOT_PARENT)
    return_code = 0
    port: int | None = None
    try:
        for sub in ("home", "config", "data", "state", "cache", "browse", "bin"):
            os.makedirs(os.path.join(root, sub), mode=0o700, exist_ok=True)
        seeded = seed_configs(root)
        port = pick_ephemeral_port()
        if port == LIVE_PORT:
            raise RuntimeError("refusing the live relay port 19988")
        summary["ephemeral_port"] = port
        env = base_env(root, port)
        if env.get("HOME", "").startswith("/root") or not env["OPENCODE_BROWSER_HOME"].startswith(root):
            raise RuntimeError("isolated environment is not rooted in the temp root")

        # Recognition: an unknown agent error lists the supported agents before any side effect.
        invalid = run(binary, ["install", "--agent", "definitely-not-an-agent"], env, root, args.timeout)
        error_text = invalid.stderr + invalid.stdout
        listed = all(name in error_text for name in TARGET_AGENTS)
        if invalid.returncode == 0 or not listed:
            raise RuntimeError("unknown-agent error did not list opencode, codex, claude and gemini")
        summary["agent_registry"] = {"unknown_agent_rejected": True, "lists_opencode_codex_claude_gemini": listed}

        # First install: writes all four agent configs; connect step is refused by AUTOSTART=0.
        install_args = [
            "install",
            "--agent",
            *TARGET_AGENTS,
            "--no-open",
            "--no-wait",
            "--no-modify-path",
        ]
        first = run(binary, install_args, env, root, args.timeout)
        connect_blocked = "automatic relay startup is disabled" in (first.stderr + first.stdout)
        added_lines = sum(1 for name in ("OpenCode", "Codex", "Claude Code", "Gemini CLI") if f"Added rowser to {name}" in first.stdout)
        summary["install"] = {
            "exit_code": first.returncode,
            "connect_step_blocked_by_autostart": connect_blocked,
            "added_lines": added_lines,
        }
        if added_lines != len(TARGET_AGENTS):
            raise RuntimeError(f"install did not report adding all four adapters ({added_lines}/4)")
        if first.returncode != 0 and not connect_blocked:
            raise RuntimeError("install failed for an unexpected reason")

        expected_entry = os.path.join(root, "browse", "bin", "rowser")
        if not os.path.isfile(expected_entry) or not os.access(expected_entry, os.X_OK):
            raise RuntimeError("install did not place the isolated temp binary")

        opencode_path = os.path.join(root, "config", "opencode", "opencode.json")
        codex_path = os.path.join(root, "home", ".codex", "config.toml")
        claude_path = os.path.join(root, "home", ".claude.json")
        gemini_path = os.path.join(root, "home", ".gemini", "settings.json")
        home = os.path.join(root, "home")
        missing_seed = [path for path in (opencode_path, codex_path, claude_path, gemini_path) if path not in seeded]
        if missing_seed:
            raise RuntimeError("seeded config paths are inconsistent")

        adapters = {
            "opencode": validate_opencode(opencode_path, port, expected_entry, home),
            "codex": validate_codex(codex_path, port, expected_entry),
            "claude": validate_claude(claude_path, port, expected_entry),
            "gemini": validate_gemini(gemini_path, port, expected_entry),
        }
        summary["adapters"] = adapters
        summary["multi_agent_same_root"] = True

        config_texts = {}
        for name, path in (("opencode", opencode_path), ("codex", codex_path), ("claude", claude_path), ("gemini", gemini_path)):
            with open(path, "r", encoding="utf-8") as handle:
                config_texts[name] = handle.read()
        assert_no_secret_material(config_texts)
        summary["no_secret_material"] = {
            "synthetic_canary_values_absent": True,
            "secret_env_names_absent": True,
            "entry_env_keys_whitelisted": True,
        }

        # No relay, pairing or browser state should exist in the isolated root.
        forbidden = ["relay-token", "browsers.json", "pairing-codes.json", "extension-pairing"]
        browse_root = os.path.join(root, "browse")
        for base, _dirs, files in os.walk(browse_root):
            for name in files:
                if name in forbidden or name == "relay.json":
                    raise RuntimeError("install started a relay or pairing state despite AUTOSTART=0")
        summary["no_relay_or_pair_started"] = True

        settings_path = os.path.join(root, "browse", "settings.json")
        if not os.path.isfile(settings_path):
            raise RuntimeError("install did not write settings.json in the isolated root")
        mode = os.stat(settings_path).st_mode & 0o777
        summary["settings_private"] = (mode & 0o077) == 0

        # Idempotent re-run: config bytes must not change.
        before_hashes = {name: sha256_file(path) for name, path in (("opencode", opencode_path), ("codex", codex_path), ("claude", claude_path), ("gemini", gemini_path))}
        second = run(binary, install_args, env, root, args.timeout)
        after_hashes = {name: sha256_file(path) for name, path in (("opencode", opencode_path), ("codex", codex_path), ("claude", claude_path), ("gemini", gemini_path))}
        unchanged = before_hashes == after_hashes
        already_lines = (second.stdout + second.stderr).count("already has browse")
        summary["idempotent_rerun"] = {
            "exit_code": second.returncode,
            "config_hashes_unchanged": unchanged,
            "already_has_browse_lines": already_lines,
            "connect_step_blocked_by_autostart": "automatic relay startup is disabled" in (second.stderr + second.stdout),
        }
        if not unchanged:
            raise RuntimeError("idempotent re-run changed an agent config")
        if already_lines < len(TARGET_AGENTS):
            raise RuntimeError("idempotent re-run did not report all agents already configured")

        # status --json and doctor --json in the isolated env (read-only; no relay started).
        tree_before_readonly = tree_files(root)
        status_result = run(binary, ["status", "--json"], env, root, args.timeout)
        if status_result.returncode != 0:
            raise RuntimeError(f"isolated status --json failed with exit {status_result.returncode}")
        status_json = json.loads(status_result.stdout)
        setup = status_json.get("setup", {})
        status_agents = sorted(item.get("name") for item in setup.get("agents", []) if isinstance(item, dict))
        summary["status_json"] = {
            "exit_code": status_result.returncode,
            "installed": bool(setup.get("installed")),
            "opencode_mcp_configured": bool(setup.get("mcp")),
            "configured_agents": status_agents,
            "relay_running": bool(status_json.get("relay", {}).get("running")),
        }
        if status_agents != sorted(TARGET_AGENTS) or not setup.get("mcp"):
            raise RuntimeError("status --json did not report the four configured agents and OpenCode mcp")
        if status_json.get("relay", {}).get("running"):
            raise RuntimeError("status --json reported a running relay in the isolated root")

        doctor_result = run(binary, ["doctor", "--json"], env, root, args.timeout)
        doctor_json = json.loads(doctor_result.stdout)
        adapter_entries = doctor_json.get("adapters", {}).get("entries", [])
        adapter_surfaces = {
            entry.get("name"): {
                "configured": entry.get("configured"),
                "requested": entry.get("requested"),
                "surface": entry.get("surface"),
                "source": entry.get("source"),
                "installSurface": entry.get("installSurface"),
            }
            for entry in adapter_entries
            if isinstance(entry, dict)
        }
        summary["doctor_json"] = {
            "exit_code": doctor_result.returncode,
            "schema": doctor_json.get("schema"),
            "ok": doctor_json.get("ok"),
            "profile": doctor_json.get("profile", {}).get("name"),
            "relay_state": doctor_json.get("relay", {}).get("state"),
            "extension_detected_profiles": doctor_json.get("extension", {}).get("detectedProfiles"),
            "adapter_surfaces": adapter_surfaces,
            "check_ids": [check.get("id") for check in doctor_json.get("checks", []) if isinstance(check, dict)],
        }
        if doctor_json.get("schema") != 1 or doctor_json.get("relay", {}).get("state") != "absent":
            raise RuntimeError("doctor --json did not report schema 1 with an absent relay")
        if doctor_json.get("profile", {}).get("name") != "rowser":
            raise RuntimeError("doctor --json did not report the rowser profile")
        if doctor_json.get("adapters", {}).get("relayEnv") is not None:
            raise RuntimeError("doctor --json reported an unexpected relay surface override")
        for name in TARGET_AGENTS:
            row = adapter_surfaces.get(name)
            if not row or not row["configured"] or row["surface"] != "plain" or row["source"] != "entry" or row["installSurface"] != "plain":
                raise RuntimeError(f"doctor --json did not report the declared plain surface for {name}")
        if "adapter-surface" not in summary["doctor_json"]["check_ids"]:
            raise RuntimeError("doctor --json did not report the adapter-surface check")
        tree_after_readonly = tree_files(root)
        if tree_before_readonly != tree_after_readonly:
            raise RuntimeError("status/doctor wrote files into the isolated root")
        summary["readonly_queries_left_tree_unchanged"] = True

        # Cleanup of the temp root is done in finally; hygiene checks run afterwards.
        return_code = 0
    except Exception as error:  # noqa: BLE001 - prints a short reason, never secret values
        summary["error"] = f"{type(error).__name__}: {error}"
        return_code = 1
    finally:
        shutil.rmtree(root, ignore_errors=True)

    temp_removed = not os.path.exists(root)
    leftover_procs = processes_referencing(root)
    port_closed = False
    if port is not None:
        try:
            with socket.create_connection(("127.0.0.1", port), timeout=0.3):
                pass
        except OSError:
            port_closed = True

    pid_558_after = proc_exists(LIVE_PID)
    chrome_after = chrome_count()
    zombies_after = zombie_count()
    live_stats_after = path_stat_snapshot()
    summary["hygiene_after"] = {
        "pid_558_alive": pid_558_after,
        "chrome_processes": chrome_after,
        "zombies": zombies_after,
        "leftover_temp_processes": leftover_procs,
        "temp_port_closed": port_closed,
        "temp_root_removed": temp_removed,
        "live_config_metadata_unchanged": live_stats_before == live_stats_after,
    }
    if return_code == 0:
        problems: list[str] = []
        if not temp_removed:
            problems.append("temp root was not removed")
        if leftover_procs:
            problems.append(f"{leftover_procs} process(es) still reference the temp root")
        if not port_closed:
            problems.append("temp port still answered after cleanup")
        if pid_558_before and not pid_558_after:
            problems.append("live relay pid 558 disappeared")
        if chrome_after != chrome_before:
            problems.append(f"Chrome process count changed: {chrome_before} -> {chrome_after}")
        if zombies_after > zombies_before:
            problems.append(f"zombie count grew: {zombies_before} -> {zombies_after}")
        if live_stats_before != live_stats_after:
            problems.append("live config/browse metadata changed")
        if problems:
            summary["error"] = "; ".join(problems)
            return_code = 1
        else:
            summary["ok"] = True

    print(json.dumps(summary, indent=2, sort_keys=True))
    return return_code


if __name__ == "__main__":
    sys.exit(main())
