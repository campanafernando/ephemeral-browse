# Rowser mobile V1 prep (templates only)

Status: **prep scaffold, no APK built or shipped**. Dated 2026-12-17 for pilot **0.0.1**
(no GA, formal acceptance = operator). This directory holds placeholder-only config templates
and a pure-Node validator for the TWA/PWA path (Option A). Nothing here is wired into the
relay, `/ui/` or the extension; no signing keys, real hostnames, fingerprints or secrets live
in this tree.

See [`../docs/rowser/MOBILE-PREP.md`](../docs/rowser/MOBILE-PREP.md) for the decision matrix,
open operator gates and the post-gate plan.

## Files

| Path | Purpose |
|---|---|
| `pwa/manifest.webmanifest.template.json` | Draft PWA manifest, `start_url`/`scope` under `/ui/`, official raster icon names/dimensions. **Not** copied into `ui/` until OP-3/OP-4/C13 decisions. |
| `twa/twa-manifest.template.json` | Draft bubblewrap TWA manifest with `<C13_OPERATOR_HOST>` and `<PACKAGE_ID>` placeholders. No signing keys or fingerprints. |
| `twa/assetlinks.template.json` | Draft Digital Asset Links statement with placeholder package and `<RELEASE_SIGNING_SHA256_FINGERPRINT>`. Must **not** be wired into relay routes; serve at `https://<C13_OPERATOR_HOST>/.well-known/assetlinks.json` after the C13/TLS edge exists. |
| `validate.mjs` | Pure Node stdlib validator: JSON parse, placeholder-only checks, `/ui/` scope, official icon names/dimensions, assetlinks shape, no secret/PII/data-bearing fields, relay wiring guard, read-only official raster availability + OP-3 icon budget report. |

## Run

```sh
node mobile/validate.mjs        # exit 0 on template success; non-zero on violation
node mobile/validate.mjs --help
```

Exit 0 means the templates are valid placeholder-only scaffolds. It does **not** claim an APK
is buildable or shippable: the validator reports the measured OP-3 icon-cap overage of the
official rasters as a gated blocker (assets are not copied into `ui/`).

## Hard non-claims

- No APK was built, signed, installed or shipped; no Android toolchain is installed on this host.
- No mobile/remote connectivity exists: the relay is loopback HTTP only and rejects non-local
  peers; `/ui/` is a static, tokenless shell with no live data.
- No PWA manifest, icon set, service worker, cache or storage is wired into `/ui/`; do not add
  data-bearing UI or a service worker without the operator gates (C13, UI/UX-03, OP-3/OP-4,
  Q2/OP-5, OP-6, OP-10, OP-13, release signing/publish).
- Signing keys, keystores, real hostnames, real package ids and certificate fingerprints are
  operator-supplied at execution time from the secret store; never commit them.
