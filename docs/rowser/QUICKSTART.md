# Rowser — quickstart (pilot 0.0.1)

> **Pilot 0.0.1**, initial/in evolution/to be tested — not GA. Behavior and numbers may
> change. Honest limits in [`LIMITATIONS.md`](LIMITATIONS.md); formal acceptance = operator.
> This quickstart does not promise `//content`, CEF at runtime or a product UI (the UI in
> [`V1-UI-UX.md`](V1-UI-UX.md) is spec/wireframe, not yet implemented).

## 1. Prerequisites

- Stable Rust (edition 2024; toolchain pinned in the repo), Node 22+ for the legacy TS extension/CLI.
- Real Chrome-family for integration tests via `BROWSE_TEST_CHROME`
  (without Chrome, tests requiring a browser are skipped — a phase gate **does not** accept skips).

## 2. Build and tests

```bash
cd rust
cargo build --workspace --locked
BROWSE_TEST_CHROME=/path/to/chrome cargo test --workspace --locked -- --test-threads=1
./target/debug/rowser --version   # inherited internal numbering (0.4.0); declared pilot = 0.0.1
```

Per-lane gates: `F` = `cargo fmt --all -- --check`;
`G1` = `cargo clippy --workspace --all-targets --locked -- -D warnings`.

## 3. Run (relay + MCP)

```bash
./target/debug/rowser serve        # HTTP/WS relay on 127.0.0.1:19988 (configurable)
./target/debug/rowser mcp serve    # MCP stdio (same behavior as `rowser mcp`)
./target/debug/rowser status
./target/debug/rowser doctor       # read-only diagnosis; add --json for machines
```

`ephemeral-browse` is the compatibility alias. `OPENCODE_BROWSER_*` variables,
XDG state and protocol v3 remain as upstream — see [`INTEGRATION.md`](INTEGRATION.md).
The updater **does not** query the upstream service by default; there is an update only with
an explicit `OPENCODE_BROWSER_RELEASE_SERVICE`.

**Doctor and deploy:** `rowser doctor [--json]` reports version, profile, paths/permissions,
Chrome, relay probe, extension/protocol and update config without writing anything or
starting/stopping the relay (exit 1 only on a failed check). Systemd unit, env example,
optional compose file and smoke script live in `deploy/` (`deploy/README.md`). Installing the
unit or switching the live relay on `:19988` is an **operator gate**.

## 4. Rowser profile and rollback

The `rowser` binary uses the **Rowser profile by default**; the legacy `browse` /
`ephemeral-browse` aliases stay on the legacy profile.

| Binary / setting | Tools |
|---|---|
| `rowser` default | **46** MCP tools (Labs off) / **47** registered |
| `browse` / `ephemeral-browse` default | **35** (Labs off) / **36** registered |
| `--profile rowser` or `ROWSER_PROFILE=rowser` | 46 / 47 |
| `--profile legacy` or `ROWSER_PROFILE=legacy` | 35 / 36 |

- Overrides, highest first: `--profile rowser|legacy` → `ROWSER_PROFILE`
  (`OPENCODE_BROWSER_PROFILE` fallback) → `OPENCODE_BROWSER_ROWSER_TOOLS` → `ROWSER_TOOLS` →
  executable name. Booleans accept `1|true|on|yes`; any other present value is OFF.
- `rowser --profile legacy serve` and `ROWSER_PROFILE=legacy rowser serve` are the rollback
  paths; `OPENCODE_BROWSER_ROWSER_TOOLS=0` also turns the Rowser tools off on `rowser`.
- An auto-started relay inherits the effective profile (flag and env).
- ON includes `spawn_raptor`, `hunt`, `ax_snapshot`, `act`, `imprint_save`/`imprint_clone`,
  `request_flare`, `vault_fill`, `vault_totp`, `human_control`. Counts are **measured** via
  real `tools/list` (do not derive from a list). Protocol v3 does not change.
- **Immediate rollback:** switching to legacy returns 35/36; P0 auth fields are optional and
  the v1 journal remains readable.

## 5. Minimal agent example

```text
navigate({ url: "https://example.com" })
snapshot({ tab: 12 })
vault_fill({ tab: 12, secret_ref: "vault://browser/media/password", selector: "#password" })
handoff({ tab: 12, message: "Resolve the captcha and click Continue" })
```

Secrets only by `vault://` ref with blind `fill_secret` (output `[hidden: N characters]`);
never a value in chat/log/snapshot. The `human_control` token goes out-of-band, never in
tool output. Captcha/2FA/passkey always belong to the human (`handoff`/`HumanRelay`) —
no bypass/solver.

## 6. Next step

Read [`LIMITATIONS.md`](LIMITATIONS.md) before trusting a capability; current status in
[`ROADMAP.md`](ROADMAP.md); open items and decisions in [`V1-BACKLOG.md`](V1-BACKLOG.md);
canonical index in [`README.md`](README.md).
