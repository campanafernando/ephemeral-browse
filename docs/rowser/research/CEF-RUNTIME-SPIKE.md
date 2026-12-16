# CEF runtime spike: real CEF host speaking the HostOp protocol

> **Research/evidence note.** Measured on 2026-12-16 in lane `f8-cef-host` of the
> EPHEMERAL workspace. This note records a technical spike: it does **not** close
> §12-6, does not describe a `//content` runtime, and promises nothing about
> production. The operator decision/amendment on the engine remains open.

## Scope

Question: can a real, prebuilt CEF runtime be driven off-screen on this host
(no X server) and can a C++ program implement the Rowser `HostOp` protocol
(`rust/crates/rowser-engine/src/content_host.rs`, protocol v1) well enough that
the Rust `ContentEngine`/`HostBackend` boundary works against it end-to-end?

Answer measured here: **yes for the core protocol** (hello, tabs, navigate,
read url/title/text, act fill/click, close, shutdown, typed errors), with
`ax_snapshot` honestly `Unsupported`. No Chromium `//content` build was made and
no new Rust dependency was added.

## Artifacts and toolchain

| Item | Value |
|---|---|
| CEF distribution | `cef_binary_156.0.35+gee5e2fa+chromium-156.0.8078.149_linux64` (prebuilt, reused from the p6-02 artifact set; not downloaded again) |
| CEF / Chromium | `156.0.35`, Chromium `156.0.8078.149`, CEF commit `ee5e2fa6b9f1e76853dbb0e88f866bbbca58ee78` |
| `libcef.so` | 1,480,954,232 bytes (release) |
| Wrapper | prebuilt `libcef_dll_wrapper.a`, 179 objects, DCHECK-enabled build |
| Compiler | `g++` (Debian 12.2.0-14) `-std=c++20 -O2` |
| Host source | `engine/cef-host/main.cc` (~950 lines), `Makefile`, `smoke.py`, `fixture/index.html` |
| Rust harness | external cargo project under `/tmp/opencode/f8-cef-host-build/rust-harness` depending on `rowser-engine` by path; workspace tests/counts untouched |

## What the host implements

One process, one profile, windowless (off-screen) rendering. Every CEF call runs
on the UI thread; stdin is read on a separate thread and posted as UI tasks.

| HostOp | Behaviour |
|---|---|
| `hello` | `{"protocol":1,"name":"rowser-cef-host-spike"}`; a request for another protocol is still answered with this build's version and the client refuses it |
| `open_tab` / `attach_tab` / `tabs` / `close_tab` | windowless browsers, host-local i64 tab handles; `close_tab` answers `closed` after CEF destroyed the browser |
| `navigate` | answers on the main-frame load end with the committed URL and a monotonic document id; `ERR_ABORTED` from a superseded load is ignored, the new load's outcome is used |
| `read` `Url` / `Title` / `Text{selector}` | URL and title from the browser; text through a real JS bridge (`CefMessageRouter` + `CefMessageRouterRendererSide` + `cefQuery`), `document.querySelector(selector).textContent`, `body` for an empty selector |
| `act` `Fill` / `Click` | DOM existence checked by the page script, then value + `input`/`change` events or `.click()`; `Missing` only when nothing matched |
| `ax_snapshot` | honest `Unsupported` (no `CefAccessibilityHandler` wired) |
| `shutdown` | answers once, closes every browser, quits the loop, `CefShutdown` |

Wire shape matches serde exactly (this matters: the first version assumed a flat
shape): requests are `{"id":N,"op":{"op":"hello","protocol":1}}` and answers are
`{"id":N,"result":{"result":"hello","protocol":1,"name":"..."}}`. A flat request
is still accepted for manual probing.

## Measured evidence

Environment: 48 CPUs, no `DISPLAY`, container without a session bus, `/dev/shm`
62 MB, overlay filesystem. Run directory holds `libcef.so` (hard link), the CEF
`Resources` contents, `locales/`, `v8_context_snapshot.bin` and the host binary.
Flags: `--no-sandbox --disable-dev-shm-usage --ozone-platform=headless --disable-gpu`.

| Measurement | Value |
|---|---|
| Handshake latency (spawn → hello answer) | 93 ms |
| Navigate (loopback fixture → load end) | 43 ms |
| Whole protocol smoke run | 737 ms |
| CEF process tree at loaded page | 8 processes, summed RSS 740,416 kB (browser process 185,048 kB; sum double-counts shared pages) |
| Off-screen paint callbacks observed | 1–2 per run (counted only; pixels never read or logged) |
| Exit | code 0; no child process survived the bounded grace period |
| Rust boundary: launch (handshake) | 98.9 ms |
| Rust boundary: `open_tab` | 112.6 ms |
| Rust boundary: full run incl. shutdown | 545.8 ms (warm cache) |

Functional results from the Rust boundary against the real C++ host
(`/tmp/opencode/f8-cef-host-logs/rust-harness-evidence.out`):

```
navigate url=http://127.0.0.1:18080/index.html document=DocumentId(1)
read title=Title("CEF Spike Fixture")
read #content=Text("real page text")
read body=Text("\n    hello cef\n    real page text\n    \n    press\n  \n\n")
act fill=Filled { selector: "#name" }
act click=Clicked { selector: "#btn" }
read #content after click=Text("clicked")
ax error=Degraded { kind: Content, reason: "the content host does not support ax_snapshot ..." }
tabs=[TabSummary { tab: 1, url: "http://127.0.0.1:18080/index.html" }]
```

Protocol error behaviour verified by `smoke.py`: wrong `hello` protocol answered
with protocol 1; non-JSON request answered `malformed` (id 0); unknown op answered
`malformed`; unknown tab answered `unknown_tab`; `ax_snapshot` answered
`unsupported`; close/shutdown answer and exit are clean.

## Technical findings worth keeping

1. **No X server needed for OSR**, but `--ozone-platform=headless` is required.
   Without it CEF fails at startup with `Missing X server or $DISPLAY` and
   `The platform failed to initialize`. With it, the browser runs, loads pages,
   executes JS and produces off-screen frames without X11.
2. **`base::DIR_ASSETS` on Linux is the directory of `libcef.so`**, not
   `CefSettings::resources_dir_path` (that feeds `chrome::DIR_RESOURCES` and
   `ui::DIR_LOCALES`). ICU data (`icudtl.dat`) is opened from `DIR_ASSETS`, so a
   deployment that keeps `libcef.so` in a different directory than the CEF
   `Resources` fails with `Invalid file descriptor to ICU data received` and a
   `CHECK` crash. Keeping both in one runtime directory fixes it.
3. **Do not mix `DCHECK_IS_ON` across the wrapper boundary.** The prebuilt
   `libcef_dll_wrapper.a` here is DCHECK-enabled; compiling the host with
   `-DNDEBUG` changes the inline ref-counted base layout and produces a bogus
   `RefCountedThreadSafe object deleted without calling Release()` abort at
   teardown. The Makefile therefore omits `-DNDEBUG`.
4. `CefFrame::VisitDOM` is renderer-only in this CEF version
   (`DCHECK(false) << "VisitDOM cannot be called from the browser process"`), and
   `ExecuteJavaScript` has no result callback; the message-router bridge is the
   working way to get values back from the page.

## Limits (honest)

- One fixture page, one tab lifecycle exercised per run; multi-tab maps exist
  but were not stress-tested.
- `ax_snapshot` is not implemented; `CaptureSeam`/screencast is not implemented
  by the host either (the Rust boundary already answers `None` for capture).
- Paint counts are low (1–2) because the spike never requests frames beyond
  resize/visibility; it proves frames are produced, not sustained frame rate.
- No sandbox (`no_sandbox` in a container as root), no GPU (software path; ANGLE
  logs X11/EGL failures without `--disable-gpu` even though pages load), no
  long-running soak, no memory profiling beyond RSS sampling, no security review
  of CEF as a dependency.
- CEF was used prebuilt; no Chromium or CEF source was built or modified. The
  wrapper archive and CEF distribution are the pinned p6-02 artifacts.
- Protocol v1 only; no capture, no accessibility, no external begin frame.
- §12-6 remains **open**: this is evidence that the CEF path is technically
  viable for the content-host seam, not a decision, not a `//content` runtime,
  and not a production commitment. Operator decision/amendment remains.

## Reproduction

```sh
# build (CEF_ROOT + CEF_WRAPPER point at the prebuilt artifacts)
make CEF_ROOT=<cef_binary_..._linux64> CEF_WRAPPER=<wrapper-build> \
     OUT=/tmp/opencode/f8-cef-host-build/cef-host

# runtime directory: libcef.so + Resources contents + locales + v8 snapshot
# smoke (starts its own loopback fixture, writes a JSON summary)
python3 smoke.py --host <deploy>/cef-host \
  --resources <CEF_ROOT>/Resources --locales <CEF_ROOT>/Resources/locales \
  --cache /tmp/opencode/f8-cef-host-build/profile \
  --log /tmp/opencode/f8-cef-host-logs/cef.log \
  --out /tmp/opencode/f8-cef-host-logs/smoke.json \
  --flag=--no-sandbox --flag=--disable-dev-shm-usage \
  --flag=--ozone-platform=headless --flag=--disable-gpu
```

Evidence kept under `/tmp/opencode/f8-cef-host-logs/`:
`smoke-evidence.json`, `host-stderr-evidence.log`, `cef-evidence.log`,
`rust-harness-evidence.{out,err}`.
