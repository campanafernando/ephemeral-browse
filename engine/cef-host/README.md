# `engine/cef-host` — real CEF content host (spike)

A minimal, real CEF/Chromium embedder that speaks the `HostOp` line-delimited JSON
protocol defined by `rust/crates/rowser-engine/src/content_host.rs` (protocol v1).
It is a **spike**: it proves the runtime works end-to-end, with an honest
`Unsupported` answer where a feature is not implemented.

## What it answers

| HostOp | Behaviour |
|---|---|
| `hello` | `{"protocol":1,"name":"rowser-cef-host-spike"}`; a wrong requested protocol is still answered with this build's version (the client refuses it). |
| `open_tab` / `attach_tab` / `tabs` / `close_tab` | windowless (off-screen) browsers; tab ids are host-local i64 handles. `close_tab` answers when CEF destroyed the browser. |
| `navigate` | loads the URL and answers on the main frame's load end (aborted/superseded loads are ignored, then the new load's outcome is used). |
| `read` | `Url`, `Title` (display-handler cache), and `Text` for any CSS selector (`document.querySelector`, `textContent`; `body` when the selector is empty). Runs through the CefMessageRouter JS bridge so the answer reflects the real page. |
| `act` | `Fill` / `Click` for any CSS selector: DOM existence is checked in the page, then the value/events or the click are applied; `Missing` is answered only when the selector matched nothing. |
| `ax_snapshot` | honest `Unsupported`: no `CefAccessibilityHandler` is wired in this spike. |
| `shutdown` | answers once, closes every browser, quits the message loop, runs `CefShutdown`. |

Wire shape is the Rust boundary's nested serde shape:
`{"id":N,"op":{"op":"hello","protocol":1}}` and
`{"id":N,"result":{"result":"hello","protocol":1,"name":"..."}}`.
A flat `{"id":N,"op":"hello",...}` request is also accepted for manual probing.

The host never logs page content, credentials or pixels: `OnPaint` only counts
frames, and answers carry only protocol values.

## Build

Needs an unpacked prebuilt CEF distribution (`CEF_ROOT`) and its prebuilt
`libcef_dll_wrapper.a` (`CEF_WRAPPER`). Nothing is downloaded.

```sh
make CEF_ROOT=/path/to/cef_binary_..._linux64 \
     CEF_WRAPPER=/path/to/wrapper-build \
     OUT=/tmp/opencode/f8-cef-host-build/cef-host
```

The Makefile deliberately does **not** pass `-DNDEBUG`: the prebuilt wrapper is a
DCHECK-enabled build, and mixing `DCHECK_IS_ON` values across the same inline
ref-counted classes is an ODR/ABI mismatch (observed as a bogus
"RefCountedThreadSafe object deleted without calling Release()" at teardown).

## Run layout (Linux)

`base::DIR_ASSETS` is the directory of `libcef.so`, not `CefSettings::resources_dir_path`
(which feeds `chrome::DIR_RESOURCES`). The runtime directory must therefore hold
`icudtl.dat`, the `*.pak` files, `locales/`, `v8_context_snapshot.bin` and
`libcef.so` (hard links are enough; see the deployment dir used by the lane).

Required flags in this container (no X server):

```
--no-sandbox --disable-dev-shm-usage --ozone-platform=headless
```

`--disable-gpu` is optional (both variants load pages; without it ANGLE/EGL
logs X11/EGL errors but the browser still runs). Without
`--ozone-platform=headless`, CEF fails with "Missing X server or $DISPLAY".

## Smoke driver

`smoke.py` starts a loopback HTTP fixture, drives the whole protocol
(handshake, tabs, navigate, reads, act, unsupported AX, error frames, close,
shutdown), samples the CEF process tree (PIDs/RSS), checks that no child
survives, and writes a JSON summary:

```sh
python3 smoke.py --host <deploy>/cef-host \
  --resources <CEF_ROOT>/Resources --locales <CEF_ROOT>/Resources/locales \
  --cache /tmp/opencode/f8-cef-host-build/profile \
  --log /tmp/opencode/f8-cef-host-logs/cef.log \
  --out /tmp/opencode/f8-cef-host-logs/smoke.json \
  --flag=--no-sandbox --flag=--disable-dev-shm-usage \
  --flag=--ozone-platform=headless --flag=--disable-gpu
```
