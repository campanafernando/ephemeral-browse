# Rowser — Brand (BRAND)

> Org: **ephemeral.co** · Product: **rowser** (in prose: Rowser) · Docs: <https://rowser.ephemeral.co>
> Original visual material preserved in [`brand/`](../../brand) — **do not redraw, do not change
> proportions/colors**. This file describes the system for consistent use in README, CLI and docs.
> `brand/BRAND.md` (original material) remains **untouched** by this consolidation.

> **Preferred brand mark: the multi-raptor icon (pack/swarm)** from
> `brand/brand-identity-swarm.jpg`; the single raptor (`brand/logo-raptor.jpg`) is
> **secondary/alternative** (D-VD2-s). Since no original vector exists, the V1 derivatives are
> **crop+scale of the raster** (never redraw/recolor), versioned in
> [`assets/v1/`](assets/v1) (`swarm-icon-*`, maskable, tile-dark, lockups, app-icon/favicon,
> empty-state, manifest) and documented in [`V1-VISUAL-DISCOVERY.md`](V1-VISUAL-DISCOVERY.md)
> §6/§8, [`V1-UI-UX.md`](V1-UI-UX.md) §3.6 and [`V1-LAUNCH-VISUAL.md`](V1-LAUNCH-VISUAL.md).
> Limitation: JPEG presentation source — soft edges at large sizes, detail is lost
> at 16 px; a vector/standalone high-resolution version must come from the brand owner before
> print/large-format use. Official palette unchanged (D-VD1).
>
> **2026-12-16 update (`f8-brand-icon` + Gemini HQ):** the V1 swarm PNG derivatives (16–512,
> maskable, tile-dark) were first regenerated from the same crop with supersampled cleanup
> (`5edca1a`) and a vector-traced set (`swarm-icon-hq.svg`/`hq-512`/`hq-1024`) was produced
> locally. The final README/HQ set is **Gemini-generated** (`swarm-icon-gemini-512.png` in
> README, `swarm-icon-gemini-1024.jpg` native download, `swarm-icon-gemini-1024.png`,
> standard/maskable/tile-dark derivatives) from the same multi-raptor reference, preserving
> the format/palette and the eyes of all raptors (including the smaller ones); saved to Drive
> `drive:rowser/brand/swarm-icons-gemini-20261216/` via backup-drive rclone (previous
> `swarm-icons-f8-20261216/` preserved). The vector or high-resolution standalone of the
> swarm symbol remains an operator/brand-owner gate; no letters/wordmark in the icon; the
> original raster source limit still applies to the brand owner's master artwork.

## Assets

| File | Use |
|---|---|
| `brand/logo-raptor.jpg` | Isolated symbol (geometric low-poly velociraptor head). |
| `brand/brand-identity-primary.jpg` | Identity sheet: horizontal lockup light/dark, desktop icon, 32/16 favicon, palette. |
| `brand/brand-identity-swarm.jpg` | Pack lockup (3 heads) for Pack/Hunt. |
| `brand/BRAND.md` | Original visual context and usage rules. |

## Palette

| Token | Hex | Use |
|---|---|---|
| Core Brand (deep slate) | `#0F172A` | Dark background, main surfaces, text on light background. |
| Burnt Rust (accent) | `#D9531E` | Action/highlight, raptor neck, decision links. |
| Secondary Accent (tactical slate) | `#475569` | Secondary surfaces, supporting text. |
| Structural Neutral (cool steel) | `#94A3B8` | Muted text, borders, inactive states. |

Flat, no decorative gradients, no extra mascots. Light background = primary version; background
`#0F172A` = dark version.

## Wordmark and tone

- Wordmark always lowercase: `rowser`. In prose/title: `Rowser`.
- Reference tagline: **“Enterprise browser — built in Rust”**.
- Tone: zero-bloat CLI/TUI; imperative, short, no adjectives. `rowser <verb> <noun> --flag`;
  each help line has one sentence.
- **Preferred** symbol = pack/swarm (`brand-identity-swarm`, D-VD2-s 2026-12-16);
  single symbol (`logo-raptor`) = secondary/alternative. V1 derivatives in
  [`assets/v1/`](assets/v1) (crop+scale of the original raster, no redraw).
- Do not use Chrome, Google, OpenCode or anomalyco brands/logos.

## Swarm glossary (exact names in code/types/CLI/protocols)

| Term | One-line definition |
|---|---|
| **Pack** | Rust control plane (tokio) — queues, concurrency, lifecycle, MCP/gRPC/UDS. |
| **Raptor** / `RaptorSession` | Isolated ephemeral session/tab (own storage context). |
| **Hunt** | Synchronized parallel wave of N Raptors, barrier + telemetry. |
| **Flank** / `FlankProxy` | Network/identity isolation per Raptor (proxy, timezone, locale, viewport, anti-leak). |
| **Imprint** | Copy-on-write encrypted snapshot of authenticated state, cloned between Raptors. |
| **Flare** | Ephemeral HITL tunnel; pauses only the blocked Raptor and destroys the session on resolution. |

## Product visual concept (UI) — 2026-12-15

The operator provided a visual concept of 3 mobile screens (**Intent Launch**, **Parallel Swarm**,
**Automated Packs**) adopted as the UX/product-intent north star: swarm operations console
(intent → Hunt → Packs), light surface with the official palette and accent `#D9531E` only in
action/progress/active tab. Structured contract, tokens, wireframe and honest map to the real
primitives: [`PRODUCT-VISUAL.md`](PRODUCT-VISUAL.md) and
[`assets/product-visual-wireframe.svg`](assets/product-visual-wireframe.svg). It does not change the original assets
in `brand/` nor redraw the symbol; the mobile/console UI is not yet implemented.

## Domains and repositories

- `ephemeral.co` — org, docs index, brand.
- `rowser.ephemeral.co` — public product docs.
- `cloud.ephemeral.co` — private control plane (auth).
- Repos: `rowser` (engine/control plane/docs), `rowser-mcp` (renamed fork of this repo),
  `ephemeral` (brand/docs). The extension keeps its id/`key`; the legacy name `browse` remains in Phase 0.
