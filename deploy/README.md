# Rowser deploy artifacts

Optional ways to run the relay as a long-lived service. They are **not** a release
channel and not a GA promise (pilot 0.0.1): the supported way to install the CLI is
still `rowser install`.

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
systemctl --user daemon-reload
systemctl --user enable --now rowser.service
systemctl --user status rowser.service
```

The unit assumes `rowser` is in `~/.local/bin` (the default `bin_root`); edit
`ExecStart=` if `rowser status` shows another executable. The sandbox lets the relay
write only under the four XDG browse roots, so a relay that needs another folder must
have it added to `ReadWritePaths=`.

## Smoke test (isolated, never the live relay)

`scripts/rowse-doctor-smoke.sh` starts a throwaway relay under a temporary
`OPENCODE_BROWSER_HOME` on an alternate loopback port, runs `rowser doctor --json`
against it, stops it, and proves doctor created nothing in a fresh root:

```bash
ROWSER_BIN=/path/to/rowser bash scripts/rowse-doctor-smoke.sh
```

It never uses port 19988, the live relay (pid 558 on this host), the operator's
profile, `opencode.json` or any secret.

## Docker (optional)

```bash
cd deploy/docker
ROWSER_BIN=$(command -v rowser) docker compose up -d
```

Linux only (`network_mode: host`), the image must be compatible with the binary's libc
(a musl/static build is safest), and it listens on 19990 so it can never collide with a
live relay on 19988.

## Operator gates

These are the operator's, never a deploy script's or an agent's:

- switching/restarting/stopping the **live relay** (this host: `:19988`, pid 558);
- changing the **profile** (`OPENCODE_BROWSER_PROFILE`) or the relay port;
- pairing a browser, entering 2FA/captcha/passkeys, or approving payment;
- moving, deleting or rotating the relay token and browser tokens.

`rowser doctor` only reports them (its `gates` list); it never acts.
