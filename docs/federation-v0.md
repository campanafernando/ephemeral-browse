# Federation v0 — one MCP, generic `lease`, stress

> Fork addendum (ephemeral-browse): describes modifications to upstream
> `anomalyco/browse` @ `8901003`. MIT License (see `LICENSE`).

## One MCP

There is exactly one MCP server: this fork's `browse mcp`. Federation is an
adaptation of this single binary, not a second server — no wrapper, new
service, or Docker change. The same `browse mcp` binary/config exposes the
new tool; rebuild/replace the binary to ship it.

## `lease` — one writer per tab (advisory, v0)

`lease { action, tab, owner, ttlSeconds? }` coordinates workers so one writer
holds a tab at a time. It is the v0 primitive for N workers racing on tabs.

| Action | Behavior |
|---|---|
| `acquire` | Grants if the tab is free, expired, or already held by the same `owner` (same-owner acquire = renew, fencing unchanged). Held by another owner → actionable error naming holder, fencing and expiry. |
| `renew` | Only the current owner; resets expiry (stored TTL unless `ttlSeconds` given). Never silently re-acquires after expiry. |
| `release` | Only the current owner; on a free/expired tab it is an idempotent success. |
| `status` | Held/free, plus `owner`, `fencing`, `expiresInMs`, `tab`. A free tab reports the last fencing issued. |
| `list` | All active leases, tab-sorted (debug/stress). |

- **TTL:** `ttlSeconds` 1–3600 s, default 60. Expiry is lazy (checked on each
  call) plus a housekeeping sweep.
- **Fencing:** monotonic per tab for the life of the relay. It increments only
  on a new grant and is never reused or erased by release/expiry.
- **Tab:** must exist in the relay (numeric id, digit string, or chosen slug).
  Race contenders concurrently on the *numeric* tab id — a chosen id's busy
  guard can mask concurrent losers.
- **Advisory only:** no other tool checks a lease in v0. A worker that ignores
  `lease` can still write to the tab; enforcement is a later slice.
- **In-memory:** leases and fencing are lost on relay restart (fencing then
  resets; never compare fencing across restarts). A browser disconnect also
  drops the tab's active lease.
- **No session identity in v0:** `owner` is an explicit, self-asserted label
  (e.g. `"worker-1"`, ≤128 chars). It is not authenticated and carries no
  session/header propagation; session identity is a later slice.

Tool counts with `lease` (`pdf` Labs off): linked 34, Plain 32, Execute 6,
all_mcp 33 — up from 33/31/5/32 before it. The 26 upstream tools remain
intact and byte-identical; `lease` is the 6th fork addition (after `extract`,
`network_har`, `download`, `job_status`, `job_cancel`). Historical v1
documents that quote the earlier counts are superseded by these numbers;
their recorded v1 history is not rewritten.

## Stress

The `lease-race` scenario in `stress/scenarios.ts` races four owners
(`w0`–`w3`) on one numeric tab: exactly one `acquire` wins, the losers get
holder/fencing errors, the winner renews and releases, and the next acquire
gets fencing+1.

```sh
BROWSE_STRESS_BINARY=<built rust browse> node stress/run-scenarios.ts --only lease-race
```

The built Rust binary is mandatory: the default TS CLI
(`cli/dist/cli.mjs`) has no `lease` tool. The scenario needs a real browser
on a stress box; the local gate is the cargo unit tests plus the MCP
protocol tests (`cargo test -p browse-relay`, `cargo test -p browse --test
mcp_protocol`).
