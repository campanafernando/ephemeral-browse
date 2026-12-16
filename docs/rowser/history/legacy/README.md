# Legacy seed docs

Index of the pre-code Rowser documents. They were written before the Rust control plane existed
and describe intent, not delivered behavior; read them as history only.

These files are **not** copied into this repository: in this checkout they live in the private
seed repo `ephemeral-co/rowser` under `docs/` (and in the earlier research checkouts). They are
kept there until the canonical repository consolidation, so this archive does not duplicate
them (and does not risk copying operator data into a new tree). Nothing was moved here because
none of them existed in this worktree.

| Legacy doc | Subject |
|---|---|
| `docs/PROMPT.md` | Original product prompt for the Rowser build. |
| `docs/SPEC-GEMINI.md` | Gap analysis against the Gemini-generated spec. |
| `docs/ADDENDUM-browser-x-brand.md` | Brand × browser addendum; §7.2 is the native-human-control decision. |
| `docs/agentic-integration.md` | Early agentic integration plan. |
| `docs/brand-org.md` | Brand and organization naming notes. |
| `docs/chromium-feasibility.md` | Early Chromium/`//content` feasibility notes. |
| `docs/infra-research.md` · `docs/infra-hosting-research-2026-12-15.md` | Early hosting/infrastructure research (the dated version is superseded by [`../../research/RESEARCH-INFRA-HOSTING.md`](../../research/RESEARCH-INFRA-HOSTING.md)). |
| `docs/reality-map.md` | Map of what was claimed vs what existed at the time. |
| `docs/rowser-mcp-plan.md` | Plan for the public `rowser-mcp` fork. |
| `docs/rust-research-report.md` | Early Rust research report. |
| `docs/PHASE-*-HANDOFF.md` · `docs/PHASE-*-CONTINUE.md` | Session handoffs and continue prompts. |

When the canonical repo absorbs the seed, move these files here with `git mv` and keep this
index as their map.
