# Rowser (`rowser`)

![Rowser — pack of raptors (preferred brand)](docs/rowser/assets/v1/swarm-icon-hq-512.png)

**The agent-native browser for parallel swarms** — a Rust control plane (MCP/relay/CLI) with
zero-trust `vault://` secrets and minimal human intervention (Flare). Org:
**ephemeral.co** · docs: <https://rowser.ephemeral.co> · **Pilot 0.0.1** (initial version, in
evolution and to be tested; inherited internal numbering `0.4.0`).

> **Pilot, not GA.** Formal acceptance is the operator's, and **§12-6 remains open**
> (CEF recommended without a runtime, `ContentEngine` only with contract parity over a host
> double, no `//content`). The last measured full gate is the Phase 7 final gate @ `7e2767c`:
> F 0 / G1 0 / G2 **1347 passed / 0 failed / 2 ignored** / DOC 0 / scan clean / 35-36 OFF and
> 46-47 ON intact. Phase 8/9 fixes landed after it, so **a new final gate is pending**.
> Read [`docs/rowser/LIMITATIONS.md`](docs/rowser/LIMITATIONS.md) before trusting a capability.

> **What this is:** the Rust control plane that drives Chrome-family via extension
> (protocol v3) and Firefox-family via WebDriver BiDi (beta). **It is not** a Chromium
> `//content` embedder. The binary is `rowser` (alias `ephemeral-browse`); internal crates
> remain `browse-*` to preserve merges with upstream `anomalyco/browse` (MIT).

## Brand

Official palette: `#0F172A` Core (deep slate) · `#D9531E` Burnt Rust (accent) · `#475569`
Secondary Slate · `#94A3B8` Structural Neutral. **Preferred brand = multi-raptor icon
(pack/swarm)**, derived from `brand/brand-identity-swarm.jpg`; the single raptor is
secondary/alternative (D-VD2-s, 2026-12-16). Original visual material in [`brand/`](brand) is
preserved and **not** redrawn (`brand/BRAND.md` untouched); V1 derivatives live in
[`docs/rowser/assets/v1/`](docs/rowser/assets/v1) — see [`docs/rowser/BRAND.md`](docs/rowser/BRAND.md).

## What already works

- **CLI + MCP server** (`rowser mcp` / `rowser mcp serve`): the Rowser profile exposes 46 MCP
  tools with Labs off (47 registered); the legacy `browse`/`ephemeral-browse` profile keeps
  35 (36 registered). `plain` (OpenCode) and `execute` (other clients) surfaces.
- **Relay** (`rowser serve`, HTTP/WS on `127.0.0.1:19988` + fallbacks) that talks to the
  Chrome extension (protocol v3) and to Firefox via WebDriver BiDi.
- **Blind secrets**: `fill_secret` / `vault_fill` with ref `vault://browser/<media>/<field>`,
  HMAC v1 capability, `ref/origin/tab/fh` binding, replay cache, opt-in lease and egress guards.
- **HITL**: `handoff` (per-tab pause) + `hitl` (rect/crop/click) + stream. **Native
  HumanControl** (`rowser-stream`): take over/release, full CDP input with a coalesced pump
  (measured p95 54–71 ms, asserted ≤250 ms), disconnect grace, pixel-crop and webhook; the
  `human_control` tool also runs the auth-factor engine (`apply`) when policy proves it
  automatic. See [`docs/rowser/HUMAN-CONTROL.md`](docs/rowser/HUMAN-CONTROL.md).
- **`rowser doctor [--json]`**: read-only diagnosis of version, profile, paths/permissions,
  Chrome, relay probe, extension/protocol and updates. It never starts, stops or switches the
  relay. Deploy artifacts (systemd/env/compose/smoke) in [`deploy/`](deploy).
- **Update isolation**: the updater **does not** query the upstream service (`anoma.ly` /
  `@opencode/browse`) by default. There is an update only if `OPENCODE_BROWSER_RELEASE_SERVICE`
  points to an explicit Rowser service.

## Profiles and rollback

| Binary / setting | MCP tools |
|---|---|
| `rowser` default | **46** (Labs off) / **47** registered |
| `browse` / `ephemeral-browse` default | **35** (Labs off) / **36** registered |
| `--profile rowser` or `ROWSER_PROFILE=rowser` | 46 / 47 |
| `--profile legacy` or `ROWSER_PROFILE=legacy` | 35 / 36 |

Precedence: `--profile` → `ROWSER_PROFILE` (`OPENCODE_BROWSER_PROFILE` fallback) →
`OPENCODE_BROWSER_ROWSER_TOOLS` → `ROWSER_TOOLS` → executable name. Booleans:
`1|true|on|yes`; any other present value is OFF. An auto-started relay inherits the profile.
Counts are **measured** via real `tools/list` (protocol v3 unchanged); do not derive them
from a list. Details in [`docs/rowser/QUICKSTART.md`](docs/rowser/QUICKSTART.md) and
[`docs/rowser/MCP.md`](docs/rowser/MCP.md).

## Build, test and run

Requirements: stable Rust (edition 2024), Node 22+ for the legacy TS extension/CLI, real
Chrome for integration tests (`BROWSE_TEST_CHROME`).

```bash
cd rust
cargo build --workspace --locked
BROWSE_TEST_CHROME=/path/to/chrome cargo test --workspace --locked -- --test-threads=1

./target/debug/rowser --version     # inherited internal numbering 0.4.0; declared pilot 0.0.1
./target/debug/rowser mcp serve     # MCP stdio (same as `rowser mcp`)
./target/debug/rowser serve         # relay in the foreground
./target/debug/rowser doctor        # read-only; `--json` for machines
```

### Minimal agent example

```text
navigate({ url: "https://example.com" })
snapshot({ tab: 12 })
vault_fill({ tab: 12, secret_ref: "vault://browser/media/password", selector: "#password" })
handoff({ tab: 12, message: "Resolve the captcha and click Continue" })
```

Secrets only by `vault://` ref with blind fill (`[hidden: N characters]`); captcha/2FA/passkey
always belong to the human — no bypass/solver.

## Swarm taxonomy

| Name | Role |
|---|---|
| **Pack** | Rust control plane (relay/CLI/MCP, tab registry, queue/scheduler). |
| **Raptor** | Isolated ephemeral session/tab (today: own headless Chromium process per Raptor). |
| **Hunt** | Synchronized parallel wave of N Raptors with barrier and telemetry. |
| **Flank** | Per-Raptor network/identity isolation (proxy, timezone, locale, viewport, fingerprint coherence). |
| **Imprint** | Encrypted snapshot of authenticated state (cookies, localStorage, IndexedDB) cloned between Raptors. |
| **Flare** | Ephemeral HITL tunnel: pauses only the blocked Raptor (CAPTCHA/2FA/passkey/payment) and resumes. |

## Documentation

Canonical index: [`docs/rowser/README.md`](docs/rowser/README.md).

- [`VISION.md`](docs/rowser/VISION.md) · [`CAPACITY-AND-TRUST.md`](docs/rowser/CAPACITY-AND-TRUST.md)
  — what Rowser is for; measured capacity, trust model and honest limits.
- [`ARCHITECTURE.md`](docs/rowser/ARCHITECTURE.md) · [`SECURITY.md`](docs/rowser/SECURITY.md) ·
  [`LIMITATIONS.md`](docs/rowser/LIMITATIONS.md) · [`ROADMAP.md`](docs/rowser/ROADMAP.md) — how it
  is built, what it guarantees, what it does not, and where it is going.
- [`TOOLS.md`](docs/rowser/TOOLS.md) · [`MCP.md`](docs/rowser/MCP.md) ·
  [`INTEGRATION.md`](docs/rowser/INTEGRATION.md) — tool contracts, MCP surface, relay wiring.
- [`QUICKSTART.md`](docs/rowser/QUICKSTART.md) · [`SUPPORT-PRIVACY.md`](docs/rowser/SUPPORT-PRIVACY.md) ·
  [`LAUNCH-CHECKLIST.md`](docs/rowser/LAUNCH-CHECKLIST.md) · [`V1-BACKLOG.md`](docs/rowser/V1-BACKLOG.md)
  — running it, support/privacy/license, pilot gates and the open backlog.
- [`docs/rowser/research/`](docs/rowser/research) — dated research/evidence notes;
  [`docs/rowser/history/`](docs/rowser/history) — archived snapshots (not current truth).
- [`brand/BRAND.md`](brand/BRAND.md) — original visual context (preserved assets); [`NOTICE`](NOTICE).

## Open-core and license

Engine/protocol of this fork remain **MIT** (upstream `anomalyco/browse`, see [`LICENSE`](LICENSE)
and [`NOTICE`](NOTICE)); the open-core direction foresees open engine/protocols and a
proprietary cloud control plane in a separate process. There is no affiliation with
OpenCode/anomalyco.
