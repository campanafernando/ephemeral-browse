# Rowser deploy artifacts

Optional ways to run the relay as a long-lived service. They are **not** a release
channel and not a GA promise (pilot 0.0.1): the supported way to install the CLI is
still `rowser install`. Railway/staging prep and the operator-gated public smoke
runbook live in [`docs/rowser/RAILWAY-PREP.md`](../docs/rowser/RAILWAY-PREP.md).

| File | What |
|---|---|
| `systemd/rowser.service` | User unit that runs `rowser serve` with Rowser's profile and a read-only sandbox. |
| `rowser.env.example` | Keys-only environment file the unit reads (`EnvironmentFile=`). |
| `docker/compose.yaml` | Optional Linux container running an already built binary on port 19990. |

## systemd (user unit)

```bash
mkdir -p ~/.config/systemd/user ~/.config/rowser
cp deploy/systemd/rowser.service ~/.config/systemd/user/
cp deploy/rowser.env.example ~/.config/rowser/rowser.env   # edit if needed
chmod 600 ~/.config/rowser/rowser.env
systemctl --user daemon-reload
systemctl --user enable --now rowser.service
systemctl --user status rowser.service
```

The unit assumes `rowser` is in `~/.local/bin` (the default `bin_root`); edit
`ExecStart=` if `rowser status` shows another executable. The sandbox lets the relay
write only under the four XDG browse roots, so a relay that needs another folder must
have it added to `ReadWritePaths=`.

The environment file is **keys only**: never paste a token, pairing code, password or
other credential value into it, the repo, chat, a report or a log. Keep it `0600`
because optional secret-resolver/mint bearer keys would live there if configured
(see `rowser.env.example`; credentials belong to the operator's secret store/OpenBao
and Rowser refers to them by `vault://<app>/<name>` names). The unit enables
`ProtectKernelLogs=true` and `CapabilityBoundingSet=` (empty) in addition to the
read-only/private sandbox; stronger options such as `PrivateDevices=`,
`SystemCallFilter=@system-service`, `RestrictNamespaces=` or
`MemoryDenyWriteExecute=` are documented as candidates only, because this service
can launch a browser child and they need a real browser/systemd validation before
being enabled.

## Smoke tests (isolated, never the live relay)

### `/ui/` static-shell smoke (`scripts/deploy/smoke_ui.py`)

Python stdlib only. Local mode starts a throwaway `rowser serve` under a temp
`OPENCODE_BROWSER_HOME`/`HOME`/XDG root with a minimal scrubbed environment
(`OPENCODE_BROWSER_AUTO_UPDATE=off`, `OPENCODE_BROWSER_UPDATE_CHECK=0`,
`OPENCODE_BROWSER_AUTOSTART=0`), on a free loopback port. It refuses port `19988`
and any port held by the live relay pid `558`, never reads `service.json`, env
secrets or the relay-token value, and stops only its own spawned process group with
`SIGTERM`. It asserts the `/ui/` contract (exact CSP/security headers, cache/ETag/
304/HEAD, immutable assets, JSON 404 misses with no SPA fallback, Bearer/Host/
Fetch-Site gates, existing routes, no-data-bearing shell copy/API/no token) plus
pid 558 alive before/after, port closed, no children/zombies, Chrome unchanged and
only expected files under the temp root:

```bash
ROWSER_BIN=/path/to/rowser python3 scripts/deploy/smoke_ui.py --out /tmp/opencode/smoke-ui.json
```

`--url https://<approved-host>` is the read-only GET/HEAD public/staging mode
(no token/cookie/Authorization, TLS verification on, no redirect follow, refuses
non-http(s)/userinfo/path/port 19988). It is for a later operator-approved smoke
only: **C13 and OP-11 gates first** (see [`docs/rowser/RAILWAY-PREP.md`](../docs/rowser/RAILWAY-PREP.md)).

### `rowser doctor` smoke (`scripts/rowse-doctor-smoke.sh`)

`scripts/rowse-doctor-smoke.sh` starts a throwaway relay under a temporary
`OPENCODE_BROWSER_HOME` on an alternate loopback port, runs `rowser doctor --json`
against it, stops it, and proves doctor created nothing in a fresh root:

```bash
ROWSER_BIN=/path/to/rowser bash scripts/rowse-doctor-smoke.sh
```

Both smoke scripts never use port 19988, the live relay (pid 558 on this host), the
operator's profile, `opencode.json` or any secret.

## Docker (optional)

```bash
cd deploy/docker
ROWSER_BIN=$(command -v rowser) docker compose up -d
```

Linux only (`network_mode: host`), the image must be compatible with the binary's libc
(a musl/static build is safest), and it listens on 19990 so it can never collide with a
live relay on 19988.

Known caveats before treating the container as production-ready (not tested here:
`docker` is absent on this host and this compose file is a prep artifact only):

- `debian:bookworm-slim` is a mutable tag, not a digest pin; verify and pin a digest
  only in an operator-approved change (do not bake an unverified digest).
- `network_mode: host` shares the host network. The relay binds loopback (`127.0.0.1`)
  by default, but if the container's config sets `"hostname": "0.0.0.0"` port 19990
  becomes reachable on every interface; keep it loopback-only/firewalled and never
  publish a public listener without the C13 ingress/TLS/auth gate.
- The container runs as root with default capabilities and no read-only root;
  non-root/`read_only`/`cap_drop`/`no-new-privileges` are hardening candidates that
  need a Docker run to validate first.

## Operator gates

These are the operator's, never a deploy script's or an agent's:

- switching/restarting/stopping the **live relay** (this host: `:19988`, pid 558);
- changing the **profile** (`OPENCODE_BROWSER_PROFILE`) or the relay port;
- pairing a browser, entering 2FA/captcha/passkeys, or approving payment;
- moving, deleting or rotating the relay token and browser tokens;
- Railway cost/hard-limit or any Railway mutation (OP-11); public ingress, hostname,
  auth/tenancy/TLS (C13); installing tooling or deleting backups.

`rowser doctor` only reports them (its `gates` list); it never acts.
