# Integration log

Dated integration updates extracted from [`../INTEGRATION.md`](../INTEGRATION.md) when the doc
was made canonical (2026-12-16). Kept as written; newer blocks supersede older ones.
**Current truth: [`../INTEGRATION.md`](../INTEGRATION.md).**

> Source of truth for the integration in `rowser-integration` @ `82efabb` (2026-12-15):

> Raptor's browser-level CDP driver (`1defce1`), Rowser tools in the relay (`8530ab0`),

> `GuardedTabDriver`/`protocol_send` (`efddb6c`), Flank hardening (`401b889`),

> real Chrome E2E + `ax_snapshot` fix (`2099625`, `c523906`), `vault_totp` (`27b14f6`),

> `execute` guard vs secret registry P0-R3 (`8c63bdb`), crates `rowser-raptor`

> (`571385d`) and `rowser-pack` (`1cce7ff`), CDP limits spike P1-11 (`a145376`),

> typed `launch_raptor` + Flank geolocation P1-08/P1-10 (`38f9559`), `act` tool P3-07

> (`0704832`) + lease gate (`48805e8`) and short soak/failpoints P1-12 (`84c6133`).

> On that base also landed: P0-R4 core (`8d88f86`, merge `0e3ce14`), `hunt` tool

> P1-09 (`26b1b09`, merge `606c540`), P2-06/P2-04 (`c7cd575`, merge `467b61a`),

> P5-02/04/05 (`2b6cc8f`, merge `9584d49`), consolidated research (`ec84683`),

> RA-STREAM backpressure (`f4312f1`, merge `6ffbb2e`), P6-01 baseline (`e87932d`,

> merge `4026300`) and the `rowser-stream` merge (P0 `1abf27f` + P1 evolution `86833c0`)

> with the relay's `human_control` tool (`659309c`, final merge `3cc43c1`).

> **Gap-wave @ `4269f50`:** 100 browser-contexts browser-level in the Raptor

> (`ace2d10`/`ed61bfb`, `RaptorDriver::send_browser_command` + `browser_context_lifecycle`),

> kill+supervisor in a single test (`dd41727`/`43f62ba`, `hunt`'s `supervise` arg),

> RA-STREAM-05 partial + RA-STREAM-07 applied (`1f7f178`/`d591169`, `StreamMetrics`) and

> egress via tool measured ([`EGRESS-MEASUREMENTS.md`](../research/EGRESS-MEASUREMENTS.md), `4287ddc`/`4269f50`;

> authenticated 407 via tool **not supported**, at the time).

> **Update @ `eee9661`:** `p1-proxy-auth` (`a373bc7`, merge `cab3b7c`) closes 407 via

> tool (HTTP+CONNECT, `flank.proxyRef`+`Fetch` pump); `la-p0` (`c00ac0f`, merge `eee9661`)

> applies the `outputSchema` of the 3 tools and measures real `tools/list` counts (OFF 35/36,

> ON 46/47, `all` surface). research2 in `d431b99`.

> **Phase 1 close @ `9bef366`:** 1 h soak measured (485524 hunts/3884192 tasks, RSS

> 5500→5108 kB slope -0.1 kB/s, fds/threads flat, zombies 0; 7 passed EXIT:0);

> workspace test8 EXIT 0 **1094 passed/0 failed/2 ignored**; §12 criteria measured

> technically met (acceptance caveats in `ROADMAP.md` §12).

> **Flag default OFF: the standard surface does not change.** Live relay,

> `opencode.json`, OpenBao and panel were not touched by this integration. Real E2E

> executed: see §7.

>

> **Phase 6 update (2026-12-15, Wave 1 @ `b6398f3`):** no new tool and

> no change in this integration — `rowser-engine` is a boundary crate

> (`trait Engine` + `CdpEngine`) **not linked** to the relay or the tools (default

> `Cdp`, phases 1–5 without `cxx`); the `engine/**` scaffold is standalone. Counts

> **35/36 OFF and 46/47 ON intact** by construction (re-measurement belongs to the phase's final

> gate). P6-03 recorded by operator directive; §12-6 not closed —

> consolidation in [`P6-ENGINE.md`](../research/P6-ENGINE.md).
