# SOM — On-demand set-of-mark on `screenshot` (P3-08)

> Lane `p3-som` (Phase 3, Perception). Base `rowser-integration` @ `9d9e5f6`; lane code
> @ `30a189a` (local commit, no push/merge). EN ids.
> Implementation: `rust/crates/browse-capture/src/som.rs`; wiring in
> `rust/crates/browse-capture/src/screenshot.rs`; tests in
> `rust/crates/browse-capture/tests/som.rs` + unit tests in `som.rs`.

## 1. Contract

`screenshot` gained **one boolean option** `som` (default `false`), not a new tool:

```json
{ "tab": 1, "som": true }
```

- **Viewport PNG only**: refuses (`som works on viewport PNG screenshots only`) with
  `format` jpeg/webp, `fullPage`, `clip`, `ref`/`selector`; incompatible with `labels`
  (`use either labels or som, not both`). `scale` css/device and `path` (save) apply.
- **On demand / never primary perception**: `snapshot`/`ax_snapshot` remain the
  main path; `som` is a visual aid. The tool count stays intact
  (11 in `browse-capture::tools()`; 35/36 OFF and 46/47 ON in the relay unchanged).
- **Nothing is added to the page**: the overlay is drawn on the PNG in Rust (glyphs/tag from
  `labels.rs`, no selection script).
- Screenshot summary return:
  `som: [{ n, backend_node_id, role, name, bounds: {x, y, width, height} }]`,
  numbered 1..N, ordered by reading position (top, left, backend id), cap
  `MAX_NUMBERS = 80`. `bounds` is **viewport CSS pixels** (like
  `getBoundingClientRect`): clicking the center hits the element with the mouse tools.
- `name` is truncated to `MAX_NAME_CHARS = 80`. The map **never** carries `value` or
  `valueText`: from the AX tree only `role`, `name` and `backendDOMNodeId` are read.

## 2. B10 before any capture

Mandatory order in `ScreenshotTool::call`: `browse_page::refuse_if_password_revealed`
first (`screenshot.rs:239`; guard in `browse-page/src/secret.rs:539`, generic
message `REVEALED_PASSWORD_REFUSAL`), then argument parsing, capture and AX reading.
A filled and revealed password field (`type` ≠ `password`, visible) → `som:true`
refuses with a generic error, **with no image and no map**; re-masked, it works again.
Pixels are not redacted: that is why the guard comes before capturing/reading AX. Covered by
`som_refuses_a_revealed_password_before_capture_in_chrome` (canary in a real field;
never appears in the output/map).

## 3. Pipeline

1. B10 (above).
2. Viewport capture via the existing `capture` pipeline (normalized CSS scale).
3. `Accessibility.getFullAXTree` via `TabDriver::protocol_send`.
4. Filter (`som::candidates`): ignores `ignored`, requires an interactive role
   (button/link/textbox/searchbox/combobox/listbox/checkbox/radio/switch/slider/
   spinbutton/menuitem*/tab/option), requires `backendDOMNodeId`, deduplicates by id.
5. Bounds (`som::viewport_bounds`): `DOM.getBoxModel` (quad `border`, fallback
   `content`; coordinates already in viewport CSS) → fallback `DOM.getContentQuads`
   (document coordinates; subtracts the viewport's `page_x/page_y`).
6. `som::assemble`: clips to the viewport (intersection > 1 px), stable-sorts, caps at 80 and
   numbers 1..N.
7. `som::draw`: numbered tag at the element's top-left over the PNG; re-encodes.

## 4. Known limits

- **Viewport PNG only** (no fullPage/clip/element; like `labels`).
- **Main frame**: `getFullAXTree` on the main session; OOPIF nodes may arrive without
  resolvable bounds and are omitted (same documented limitation of `ax_snapshot`).
  A same-process iframe appears when the `backendNodeId` resolves in the main session.
- Cap of 80 numbers; tags may overlap on very close elements (same
  behavior as `labels`).
- Truncated names; a password field's `name` is the accessible label, never the value.
- B10 covers fields filled via `fill_secret` (tab registry), the same scope
  as the other captures.
- Fixed/sticky elements enter in viewport coordinates (correct by definition).

## 5. Measured evidence (2026-12-15)

```text
F   cargo fmt --all -- --check                                        exit 0
G1  cargo clippy -p browse-capture --all-targets --locked -- -D warnings   exit 0
T1  cargo test -p browse-capture --test som --locked -- --test-threads=1   6 passed / 0 failed
T2  cargo test -p browse-capture --lib --locked -- --test-threads=1        72 passed / 0 failed
REG cargo test -p browse-capture --locked -- --test-threads=1              91 passed / 0 failed
    (72 lib + 7 blind_guards + 6 live + 6 som)
```

- Pinned headless Chrome `/tmp/opencode/chrome/chrome-linux64/chrome`;
  `BROWSE_TEST_CHROME`/`OPENCODE_BROWSER_CHROME` likewise; `--test-threads=1`.
- Logs: `/tmp/opencode/p3-som-logs/{fmt,clippy,lib-tests,som-tests,regression}.log`.
- Code @ `30a189a` (base `9d9e5f6`); no push/merge/deploy.
- Named tests: `som_marks_interactive_elements_on_a_viewport_png_in_chrome`,
  `som_false_or_absent_keeps_todays_output_in_chrome`,
  `som_restrictions_are_user_errors_in_chrome`,
  `som_bounds_follow_the_scroll_offset_in_chrome`,
  `som_refuses_a_revealed_password_before_capture_in_chrome`,
  `som_is_an_option_not_a_new_tool`.

## 6. Next step

- Integration: tool documentation (`TOOLS.md`) and relay count; validation in
  `rowse_tools` if the relay's `screenshot` exposes `som` (it is the same tool).
- P3-09/P3-10/P3-11 were delivered after this lane: token median 92.30% over the 12-page
  corpus (provisional `o200k`), round-trip 58/58 = 100%, AX bench p95 8.01 ms at the Phase 3
  gate. Honest limits (provisional tokenizer, benign fixture, load-sensitive e2e p95) remain in
  [`PERCEPTION.md`](PERCEPTION.md) §3/§5.
