# Federation close-out — pointer, 5/3 drill evidence, final gates

> Fork addendum (ephemeral-browse): describes modifications to upstream
> `anomalyco/browse` @ `8901003`. MIT License (see `LICENSE`). **The frozen
> ephemeral-v1 binary (`bdd22a5`) includes none of this.**

Detail lives in [`docs/federation-v1.md`](federation-v1.md), not here:

- tool counts — §0; one MCP / no wrapper — §1;
- session identity → lease owner and opt-in `OPENCODE_BROWSER_LEASE_ENFORCE`
  (`write`/`all`) — §2;
- `vault://` refs, `fill_secret` guard order, per-tab redaction and the
  generic `HttpSecretResolver` (`OPENCODE_BROWSER_SECRET_RESOLVER_URL`) — §3;
- challenge rect (S4a) and the `hitl` tool `start`/`frame`/`click`/`status`/
  `resume` (S4b–S4d) — §4;
- tests / stress runbook — §5; OpenBao lab summary — §6.

## Production-like OpenBao drill (5/3)

Local config-mode Raft on the pinned 2.7.3 binary, **5 shares / threshold 3**
(no 1/1), volume in the drill dir, loopback only: **110/110 checks**. Proven:
init 5/3 and three distinct unseal combos (`progress=1/3`, `2/3`, unsealed at
the third); declarative audit (API enable still 400); KV v2; AppRole
least-privilege 403 matrix; snapshotter `read,update` 200 vs `update`-only 403;
same-node snapshot RPO restore; restart sealed → unseal → persisted; KV
destroy, secret-id accessor destroy, token revoke; fresh-node `-force` restore
unsealed with the **original** shares; audit log zero canary hits; node
stopped afterwards. This closes local Shamir/snapshot/restore evidence, not a
production deployment. Full setup: [`docs/openbao-lab.md`](openbao-lab.md).

## Final gates (integrated run)

Real headless Chromium (`BROWSE_TEST_CHROME`, `--test-threads=1`):

| Gate | Result |
|---|---|
| `cargo test --workspace` | green (every test binary + doc-tests) |
| `browse-page` lib + chromium (real Chrome, skips=0) | **105** + **52** |
| `browse-relay` lib | **213**, +1 ignored |
| `browse-script` lib + chromium | **11** + **6** |
| `browse-capture` lib + `blind_guards` + `live` | **66** + **7** + **6** |
| `browse-core` lib | **20** |
| `browse --test mcp_protocol` | **7** |
| `openbao_it` | 9 (no private adapter/lab configured here: the lab rows stay unverified) |
| OpenBao 5/3 drill | **110/110** (earlier drill, not rerun here) |
| `cargo clippy --workspace --all-targets -- -D warnings` | clean |
| `cargo fmt --check` | not a gate: the tree is not rustfmt-formatted (~4.6k hunks) |

The relay binary was not rebuilt, installed or restarted: the fork's `rust/`
tree carries the fixes and the orchestrator deploys them.

## Remaining limits

1. **Not deployed.** Live remains the v1 binary (`34` tools) until a signed-off
   deploy; rollback is the timestamped backup of the known-good v1 binary.
2. **OpenBao production (private hosting):** design only, zero production
   writes. Restore drill with real shares, seal monitor, TLS, rekey/barrier
   rotation and audit shipping remain operator gates.
3. **Phone/PWA UI:** private by design, not in the public fork.
4. **Stress box:** scenarios for session racing, enforcement, `fill_secret`
   and HITL are designed but not in this tree; the relay is a singleton, so a
   wrapper must restart it and assert a new pid per phase.
5. **Tab policy:** no general ownership policy beyond the lease and its opt-in
   gate; session is correlation, not authentication; leases reset on restart.
6. **Secret residuals:** the destination site still receives the value;
   screenshot/recording pixels can show text-type secrets; per-tab redaction
   has no TTL and is unbounded; cross-tab echoes are not scrubbed; no
   real-Chromium OOPIF e2e for `fill_secret` in this tree (see
   `federation-v1.md` §3).
