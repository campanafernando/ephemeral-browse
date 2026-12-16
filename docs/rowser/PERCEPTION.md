# Rowser — Perception (Phase 3): AX, SoM, tokens, round-trip, perf and limits

> **Status (2026-12-15, docs @ `803902f` on `rowser-integration`):** `ax_snapshot`, `act` and
> `screenshot{som:true}` are **integrated in the Rowser profile** (the legacy profile preserves 35 MCP tools
> / protocol v3) and the criteria of §12-3 were **measured**: token median, round-trip,
> proptest pruning, p95 of 5k nodes, caps, byte-identical `"aria"` mode and documented OOPIF
> limitation. **Phase 3 is not declared closed**: the measurements hold for fixtures/loopback and
> a fixed corpus; gaps in §5. EN ids; no secret/PII.

> **Final gate @ `803902f` (2026-12-15, new target dir `/tmp/opencode/target-final3`):** F 0;
> G1 workspace clippy `-D warnings` 0; G2 workspace `--test-threads=1` with pinned Chrome
> **1218 passed / 0 failed / 2 ignored** (88 binaries + 14 doc-tests; EXIT 0); `cargo doc
> --workspace --no-deps --locked` 0 with 11 pre-existing warnings; `cargo bench -p browse-relay
> --bench ax --locked` p50 2.83 / p95 8.01 / p99 9.64 ms; `ax_e2e` O2 p95 **462 ms** (p50 381,
> max 492; n=30) / previous run 375 ms (debug 613 ms); diff secret/PII scan 0 real hits;
> live relay pid 558 intact. Logs `/tmp/opencode/final-gate-p3/logs/`.

> Detailed sources: [`PERCEPTION-TOKENS.md`](research/PERCEPTION-TOKENS.md) (corpus/tokenizer),
> [`SOM.md`](SOM.md) (SoM), [`TOOLS.md`](TOOLS.md) §4–§5 (tool contract),
> [`ROADMAP.md`](ROADMAP.md) §6/§12, [`RESEARCH-ACTIONS.md`](research/RESEARCH-ACTIONS.md) (LA-P0-03,
> LA-P1-03, RA-PERF-05/PF-P1-08). Lane reports are part of the session history, not of this
> repository.

> Markers: **[E]** measured in this phase · **[C]** read in code/docs · **[P]** proposal/threshold,
> not a measurement.

## 1. Contract and use

### 1.1 `ax_snapshot` (relay, Rowser profile)

Source: `rust/crates/browse-relay/src/rowse.rs` (`AxOptions` `:586`, `collect_ax` `:836`,
`AxSnapshotTool` `:1007`).

| Arg | Default | Limit | Behavior |
|---|---|---|---|
| `tab` | required | — | Raptor/relay tab; resolved by the tab driver. |
| `mode` | `compact` | `compact` \| `aria` \| `ax` | `compact` = text lines; `ax` = structured JSON; `aria` = **delegates** to the registered `snapshot` tool with `mode:"aria"`. |
| `interactive` | `false` | bool | keeps only actionable roles (`AX_INTERACTIVE_ROLES` `:621`: button, link, textbox, searchbox, combobox, listbox, checkbox, radio, switch, slider, spinbutton, menuitem, menuitemcheckbox, menuitemradio, tab, option). |
| `find` | — | text | keeps nodes whose **role or name** contains the text, case-insensitive. |
| `depth` | — | ≥0 | AX depth computed by BFS **only when** the filter is used (`ax_depths` `:700`). |
| `maxItems` | `200` | `1..1000` | cuts with `truncated` (never dumps raw HTML). |
| `includeBounds` | `true` | bool | `DOM.getBoxModel` per kept node, fallback `DOM.getContentQuads`, in a window of **16** concurrent calls (`AX_BOUNDS_CONCURRENCY` `:641`, `buffered` preserves order). |
| `maxTokens` | `2000` | `100..20000` | declared heuristic **`chars/4`** (`maxTokens*4` chars, `:874`): it is an estimate, not a real tokenizer. |

- `compact` output: `- e12 button "Save" [disabled] @x,y WxH` (`render_ax_compact` `:928`).
- `ax` output: `{nodes:[{ref, backend_node_id, role, name, state, bounds?}], count, truncated}`
  (`render_ax_json`); `output_schema` describes only that object (LA-P0-01). `compact`/`aria` are
  plain text, with no `structuredContent`.
- **There is no** `within` or `diff` in this delivery: outside the current schema; do not promise.
- `value` is **not** a field of `AxNode` (`:651-660`): it is never collected nor emitted.

### 1.2 `eN` refs, per-tab cache and TOCTOU

- Each `ax_snapshot` **mints new refs** `e1..eN` and fully replaces the tab cache
  (`store_ax_refs` `:1108`): `ref -> (backend_node_id, role)` + generation + main document in
  which they were minted (`AxRefCache` `:1093`).
- `act` resolves a `ref` **only** against the latest `ax_snapshot` of that tab (`lookup_ax_ref` `:1117`);
  a truncated/stale snapshot ref → a clear error asking for a new snapshot.
- A node with no `backend_node_id` does not enter the cache (it is not actionable by `act`).
- Before dispatching, `act` rechecks `DOM.describeNode` on the backend id (`:1309`): detached node,
  replaced node, or new document → `stale`/`Unknown ax ref` error, **nothing is dispatched** (TOCTOU).

### 1.3 `act` (relay, Rowser profile, P3-07)

Source: `rowse.rs` §act (`:1077`+), `act` spec `:2183`.

- Target: **only** `ref` (`eN`) and/or `backend_node_id`; both together must **agree**. No
  `selector`, no `x/y`, no JS, no `secret_ref`.
- Actions: `click` (clickCount/double, modifiers, position, force), `dblclick`, `fill`/`setValue`
  (select picks an option; checkbox/radio accept `checked`), `type` (optional delay/submit),
  `press`/`key`, `hover`, `select`, `scroll` (wheel over the node or `to`), `scrollIntoView`, `focus`.
- Typed text is the caller's text: **never echoed** in result/error/log; nothing enters the
  tab's secret registry (secrets remain only in `vault_fill`/`fill_secret`/`vault_totp`).
- Sent scripts are fixed functions via `Runtime.callFunctionOn` in the node's isolated world; never
  CSS derived from a page name/id, never caller JS.
- Limits: main frame (OOPIF may fail), `aria` refs do not resolve, no hit-test, no
  upload/drag/dialog.

### 1.4 `screenshot{som:true}` (capture, Rowser profile, P3-08)

Source: [`SOM.md`](SOM.md); `rust/crates/browse-capture/src/som.rs` + `screenshot.rs`.

- It is an **option** of the `screenshot` tool (default `false`), **not** a new tool: `browse-capture::tools()`
  stays at 11; relay counts intact.
- **Viewport PNG only** (refuses jpeg/webp, fullPage, clip, ref/selector); incompatible with `labels`.
- Numbered overlay drawn on the PNG in Rust + map
  `som: [{n, backend_node_id, role, name, bounds}]` (numbering 1..N, cap `MAX_NUMBERS=80`,
  name ≤80 chars, viewport CSS bounds). Only `role`/`name`/`backendDOMNodeId` are read from the AX;
  `value`/`valueText` never.
- **Never primary perception**: `snapshot`/`ax_snapshot` remain the main path; SoM is
  an on-demand visual aid.
- B10 first: `refuse_if_password_revealed` is the first call before args/capture/AX
  (`screenshot.rs:239`), so a revealed field → generic error, **with no image and no map**.

### 1.5 Current `snapshot` preserved

`mode:"aria"` is byte-identical to the current `snapshot` (§3.6); the `snapshot` tool was not changed.

## 2. Security

- **`value` never collected/emitted:** the AX projection carries ref/backend id/role/name(≤100)/state/
  bounds. Descendants `StaticText`/`InlineTextBox` under value-bearing roles
  (`textbox`, `searchbox`, `combobox`, `spinbutton`, `slider`) are pruned (`ax_value_text_nodes`
  `:738`) because Chrome mirrors the input value into them. Canaries in a real field are asserted
  absent in the E2E (`rowse_e2e`, `ax_e2e`).
- **Invariant pruning (`prune_ax_nodes` `:780`):** focused nodes are **never** pruned; an interactive role with
  a `backendDOMNodeId` is **never** pruned (even `ignored`, as the contract mandates); `ignored` outside
  that is discarded; value-mirror text is discarded except focused/actionable. Name
  normalized to 100 chars, never empties a non-empty name, unicode char-safe
  (`normalize_ax_name` `:764`).
- **Deterministic proptest (own LCG, 300 trees):** `ax_props.rs`
  `ax_prune_proptest_invariants` + `ax_prune_edge_cases` (2 tests) verify focused/actionable/
  role/name preserved and no reading of `value`.
- **B10 before capture/SoM/stream:** `screenshot` (incl. `som`) refuses with a revealed password;
  `stream_b10` (p4-relay) proves masked frames flowing, revealed → no frame published, and
  re-masked resuming ([`FLARE-AUDIT-TUNNEL.md`](FLARE-AUDIT-TUNNEL.md) §8.2).
- **`act` with no secret path:** no `secret_ref`/JS; text never echoed; the write lease
  includes `act`.
- **Fail-closed caps:** `MAX_AX_NODES` over the raw list before processing; `MAX_AX_BYTES`
  over the projected output of kept nodes **before serializing**. The error is a stable prefix
  `ResourceExhausted:` + cap name, never a node/value/name.
- **No CSS/JS derived from the page:** filters use AX role/name/structure; `act` uses the backend id;
  no caller JavaScript expression is accepted.

## 3. §12-3 measurements (command → log → total)

Common lane environment: own headless Chrome for Testing 159 at
`/tmp/opencode/chrome/chrome-linux64/chrome`, `--test-threads=1`, `CARGO_BUILD_JOBS=2`, per-lane target
dir; logs in `/tmp/opencode/p3-*-logs/`.

### 3.1 Real corpus + tokens (P3-09 / LA-P0-03) — `2a20502`

- Fixed **offline** corpus: 12 real public HTML pages, **2,047,641 bytes**, `manifest.json`
  per page with URL/date/title/bytes/**sha256**/category/license and expected counts. The test
  checks sha256+bytes on every run (tolerance 0), exact HTML counts, AX tolerance 5%
  documented. Served on loopback with CSP `default-src 'none'` (zero external network).
- Measured AX: **default compact** `ax_snapshot` (`maxItems=200`, `maxTokens=2000`,
  `includeBounds=true`) on real Chrome, 1 Raptor via `spawn_raptor`+`navigate`.
- Counters: `chars4=ceil(chars/4)`; `tiktoken-rs 0.5.9` `o200k_base` and `cl100k_base`
  (`encode_ordinary`); HF `tokenizers` with `Xenova/gpt2` (`tokenizer.json` sha256
  `cda20b8c…891e7c66`). **Declared provisional target model: GPT-4o `o200k_base`**; DeepSeek V4.1
  Flash 1214 exposes no public tokenizer → no DeepSeek number is claimed [P/pending decision].
- Result n=12 (median/p95/min/max of AX vs HTML reduction):

| counter | median | p95 | min | max |
|---|---:|---:|---:|---:|
| chars4 | 95.17% | 97.91% | 53.23% | 97.91% |
| **o200k_base (target)** | **92.30%** | 97.07% | 28.26% | 97.07% |
| cl100k_base | 92.25% | 97.04% | 28.64% | 97.04% |
| hf_gpt2 | 94.71% | 97.63% | 56.75% | 97.63% |

- Command: `cargo test -p browse-relay --test token_budget --locked -- --test-threads=1
  --nocapture` → **1 passed / 0 failed** (~20 s), named test
  `token_budget_ax_corpus_median_reduction_on_real_headless_chrome`; log
  `p3-corpus-logs/token_budget-final.log`. **Revalidated post-merge with p3-core** (orchestrator,
  same test OK in `target-p3-core`).
- Criterion §12-3/P3-09 (median ≥80%, corpus ≥10 pages): **92.30% ≥ 80% met technically
  on this corpus** [E].
- **4/12 individual pages <80%** in o200k (recorded): rust-lang-home 28.26%, books-to-scrape
  61.82%, gnu-make 64.12%, python-org-about 70.13%; the other 8 stay at 89.22–97.07%. The median
  depends on the corpus mix/size (exploratory minimal pages had a negative reduction and were
  discarded **with published numbers** in [`PERCEPTION-TOKENS.md`](research/PERCEPTION-TOKENS.md) §6) [E].
- `chars/4` error vs `o200k`: HTML median 10.48%; **AX median 42.88%** (p95 46.01%) →
  **LA-P1-03 trigger fired** (>15%) for the perception budget. Production budget **did not**
  change: `chars/4` remains a declared heuristic. Details in
  [`PERCEPTION-TOKENS.md`](research/PERCEPTION-TOKENS.md) §5.

### 3.2 Action round-trip (P3-10) — `67d0eb5`

- New test `rust/crates/browse-relay/tests/ax_roundtrip.rs` (`ax_roundtrip`), **1 passed**;
  printed result: **`58/58 = 100.00% ≥ 95%`** (7.48 s). `rowse.rs` was not touched (no real bug
  blocked).
- Honest denominator, fixed **before** acting from the 1st `ax_snapshot`
  (`mode:"ax"`, `interactive:true`, `maxItems:1000`, `maxTokens:20000`, not truncated): interactive role
  + `backend_node_id` + `state` not `disabled` + bounds with width/height > 0 in the
  initial viewport. Log: `discovered=58 planned=58 excluded_no_backend=0 excluded_disabled=0
  excluded_no_box=9 excluded_outside_viewport=0` — the 9 are `<option>`s of closed native `<select>`s
  (backend present, no box; covered indirectly by `act select` on the parent).
- Per node: fresh snapshot → `act` with `ref` + `backend_node_id` together (agreement validated) →
  verification in the DOM of the right element (hits on the expected id; for fill, the target's value and the unchanged sibling's;
  text never echoed) → re-snapshot (same backend/role/name, `checked` in state,
  unique backends).
- Measured roles (16): button 12/12 · link 6/6 · textbox 5/5 · searchbox 2/2 · spinbutton 2/2 ·
  slider 2/2 · checkbox 4/4 · radio 4/4 · combobox 3/3 · switch 3/3 · tab 3/3 · menuitem 3/3 ·
  menuitemcheckbox 2/2 · menuitemradio 2/2 · option 4/4 · listbox 1/1.
- Probes before the final result: **52/57 = 91.23%**; fixes only in test/fixture
  (spin echo-check; custom options inside `listbox`).

### 3.3 Pruning and invariants (P3-02/P3-11) — `a269f65`

- `ax_props` (deterministic proptest, own LCG): **2 passed / 0 failed**, 300 random trees
  + edge cases; focused/actionable/role/name invariants and never reading `value`.
- `rowse_tools`: **22 passed / 0 failed** (includes `ax_snapshot_caps_max_nodes_and_bytes`,
  `ax_snapshot_prune_keeps_focused_and_actionable`).
- Name normalized to **100 chars** (`normalize_ax_name`), without emptying a non-empty name.

### 3.4 Bench / p95 of 5,000 nodes (P3-11) — `a269f65` + `e49b9fb`

- Fixture: 5,000 `<button aria-label>` → **5007 raw AX nodes** measured; n=30; nearest-rank percentile;
  default compact `ax_snapshot` + bounds; real loopback Chrome.
- Base command: `cargo test -p browse-relay --test ax_e2e --locked -- --test-threads=1
  --nocapture ax_bench_p95` → **3 passed** (`ax_aria_is_byte_identical_to_snapshot`,
  `ax_bench_p95_five_thousand_nodes`, `ax_oopif_limitation`).

| Build | p50 | p95 | max | Note |
|---|---:|---:|---:|---|
| debug, before (sequential bounds) | 899 ms | 1302 ms | 1302 ms | n=20 |
| debug, after (bounds in a window of 16) | 555 ms | **613 ms** | 618 ms | debug gate |
| test profile O2 (`CARGO_PROFILE_TEST_OPT_LEVEL=2`) | 317 ms | **375 ms** | 387 ms | §12 <500 ms met in an optimized build |
| O2 without bounds (same page) | 297 ms | 348 ms | — | bounds ≈20 ms with the window |

- Decomposition (temporary instrumentation, already removed): `getFullAXTree` ≈480–490 ms, of which
  **~195 ms is `serde_json` parsing 3.87 MB** in debug; pruning ≈30 ms; depths ≈12 ms;
  sequential bounds ≈180 ms → concurrent ≈20–30 ms.
- Gate budget: `P95_BUDGET` = **500 ms** O2 / **1000 ms** debug (documented in the test). In
  debug the p95 is 613 ms >500: §12 is only met in an optimized build (375 ms) [E].
- Isolated pruning bench (`benches/ax.rs`, now `harness=false`, `e49b9fb`):
  `cargo bench -p browse-relay --bench ax --locked` → **n=30 nodes=5000 p50 2.87 ms / p95 9.37 ms
  / p99 15.09 ms / max 15.09 ms (release)**. In debug via `cargo test --bench ax` it gave
  p50 17.72 / p95 21.39 / max 21.89 ms (n=30) — different numbers per profile, both measured.

### 3.5 Caps (RA-PERF-05 / PF-P1-08) — `a269f65`

- `MAX_AX_NODES = 20_000` (`rowse.rs:645`) and `MAX_AX_BYTES = 2_000_000` (`:649`), public.
- `MAX_AX_NODES` is checked over the `getFullAXTree` raw list **before** any
  processing; 5k fixture = 5007 nodes → ~4× headroom.
- `MAX_AX_BYTES` is projected over the kept nodes **before serializing** (JSON form of
  `mode:"ax"` ≥ compact line; bounds in the worst case). Measured default output: **186 nodes / 7,959
  bytes**; with maximum budgets the projection stays <~400 KB → ≥5× headroom. The cap bars a pathological tree,
  not a normal page.
- Fake tests: **20,001 nodes** → `ResourceExhausted … MAX_AX_NODES`; **2 MB** role →
  `ResourceExhausted … MAX_AX_BYTES`; normal fixture passes; zero canaries in errors/outputs.

### 3.6 Byte-identical `mode:"aria"` — `a269f65`

- Real Chrome, fixture with text/link/inputs/textarea + password and canary values:
  `ax_snapshot({tab, mode:"aria"})` == `snapshot({tab, mode:"aria"})` **byte by byte**
  (`as_bytes()` equal); `AX-E2E-*-CANARY` canaries absent; `Password` label present.
- `snapshot` was not changed (pre-existing delegation, `rowse.rs:1054`).

### 3.7 OOPIF / iframe (measured limitation) — `a269f65`

- `ax_oopif_limitation` (real Chrome, same-origin in-process iframe):
  `ax_has_iframe=false`, `snapshot_has_iframe=true`, `aria_has_iframe=true`.
- The main session's `Accessibility.getFullAXTree` **does not include** an iframe document; `snapshot`
  and `mode:"aria"` reach it. True OOPIF (cross-site) was not measured separately, but if not even an
  in-process iframe appears in the AX, OOPIF is covered *a fortiori* by the same limitation.
- **Contract: do not promise AX coverage of iframe/OOPIF**; it is a documented limitation (§12 allows
  "covered or documented limitation").

### 3.8 SoM (P3-08) — `30a189a` (+ doc `dfd7974`)

- Tests: `browse-capture --test som` **6 passed / 0 failed** (5 real Chrome + 1 without Chrome);
  `--lib` **72 passed**; `browse-capture` regression **91 passed** (72 lib + 7 blind_guards +
  6 live + 6 som); fmt/clippy 0. Named tests in [`SOM.md`](SOM.md) §5.
- Covers: overlay actually drawn on the PNG; stable number→backend/role/name/bounds map;
  `som:false`/absent identical to the default; format/arg restrictions; bounds follow real scroll
  (40 px) and an element outside the viewport leaves the map; **B10 refuses with a revealed password** (canary in a
  real field, no image/map) and works again on re-masking.
- Limitations: OOPIF (main session), `getContentQuads` fallback not exercised on Chrome,
  up to 80 sequential `DOM.getBoxModel` per call **with no measured p95**, fixed cap 80, tags may
  overlap.

## 4. P4 / P5 / research status (summarized; details in their own docs)

- **P4 relay (`8304a9c`, merge `716a331`):** B10 in the stream (`FrameGate`; `stream_b10` 1 passed), `request_flare` ↔
  unified `HumanControl` (`FlareActor`, out-of-band token; `flare_unified` 1 passed), `protocol_send` gate
  in dispatch with a minimal allowlist (`protocol_send_gate` 1 passed), durable reaper
  (atomic `PauseJournal` 0600; `durable_reaper` 2 passed), audit `expect` removed, `human_control`
  3 passed, `rowse_e2e` 1 passed; `rowser-flare` crate 46, `rowser-stream` lib 20. WebRTC/QUIC **not**
  started. Remaining limits: nested `execute`, `GuardedTabDriver`, single-host journal, TTL
  token×pause, in-memory key/replay → [`FLARE-AUDIT-TUNNEL.md`](FLARE-AUDIT-TUNNEL.md) §8.
- **P5 vault (`2f05c8d`, merge `11ab03b`; wired later):** per-`(raptor,tab)` `ScopedSecretRegistry` with zeroize/drop and
  closed-field `VaultAuditRecord`; `rowser-vault` 61 passed, `audit_ids` 4, `rowse_tools` 20.
  **Live wiring done in `p5-wiring` (`0c1df3b`) and residuals closed with limits in `p5-residual` (`eb72999`)**:
  the registry/audit are on the live path (G1/G2 closed with limits) → [`VAULT-AUDIT.md`](VAULT-AUDIT.md).
- **Research (`4556f9c` + bench `e49b9fb`):** PF-P0-01 baseline measured (`PF-P0-BASELINE.md`:
  `ax_prune` 5k p50 3.037 ms/p95 5.968 ms release); **PF-P0-02 dhat blocked** (dhat outside the
  offline cache; labeled proxy only, never called dhat); P6-01 baseline re-measured at the time.
  Later phases: P6-01 corpus of 216 sessions measured (**40.1% blocked**, attribution not
  proven), CEF evaluated and recommended and a **CEF runtime spike executed 2026-12-16**
  (no production engine; AX unsupported), P6-03 registered by operator
  directive, and §12-6 remains **not closed** ([`P6-ENGINE.md`](research/P6-ENGINE.md),
  [`CEF-RUNTIME-SPIKE.md`](research/CEF-RUNTIME-SPIKE.md)).

## 5. Gaps, limitations and risks (all)

1. **Synthetic/loopback fixtures**: the round-trip runs a benign page generated in the test (no SPA,
   re-render, navigation, virtualization); the rate was not measured on the real web.
2. **Corpus and tokenizer**: 12 pages, 1 day, concentrated sources, static HTML without CSS/JS;
   the median depends on the mix; `o200k` is a provisional target; `chars/4` errs 42.88% on the AX.
3. **p95 O2 vs debug**: 375 ms O2 meets §12; 613 ms in debug does not. The floor is Chrome's/CDP parsing,
   outside this lane. p95 is load-sensitive (another lane's Chrome runs in parallel; isolated G2).
4. **Caps are a backstop**: `MAX_AX_BYTES` with default/maximum budgets does not burst on a real page;
   calibrating a cap too low would cut a legitimate page.
5. **Pruning keeps actionable `ignored`** (contract invariant) → possible noise on a real page.
6. **OOPIF/iframe**: outside the main AX (measured); `act` and SoM inherit the limitation.
7. **SoM**: viewport PNG only, main frame, cap 80, no latency p95 (80 sequential bounds),
   tags may overlap.
8. **P5 limits**: the registry/audit are wired, but `values()` returns plaintext `String`
   copies (not zeroized), the registry is memory-only (restart loses it), and OTP wiring in
   `request_flare` is not done (`VAULT-AUDIT.md` §6).
9. **P4 risks**: nested `execute` outside the gate, `GuardedTabDriver` delegates, local journal, TTL
   token×pause, in-memory key/replay, B10 cost per frame.
10. **Phase 3 declares no UI/mobile/product**: SoM is an aid; there is no new visual surface; Phase 7
    remains backlog. No phase 0/4/5/6 is declared closed by this documentation.
11. **Counts intact**: legacy profile 35 MCP tools (36 registered, `pdf` Labs); Rowser 46/47 Labs off/on
    (measured via real `tools/list`, LA-P0-04) — no new tool in this phase; `screenshot` only gained
    the `som` param.

## 6. Next step

1. Operator/client decision on the **token target model**; if the LA-P1-03 trigger is accepted, a dedicated lane
   for a real tokenizer in the perception budget (the preferred target's HF).
2. Repeat the round-trip and tokens over real pages with re-render/navigation before promising ≥95%
   outside loopback; measure the SoM p95 on a dense page.
3. Phase 3 final gate ran @ `803902f` (1218/0/2); §12-3 is evaluated technically with formal
   acceptance = operator.
4. Follow P4/P5/P7 through their own backlogs; Phase 6 runs only inside the registered operator
   directive and with measured evidence (§12-6 not closed).
