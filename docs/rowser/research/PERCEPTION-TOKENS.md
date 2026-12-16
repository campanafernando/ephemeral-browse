# Rowser — Perception: tokens (LA-P0-03 / P3-09)

> **Research/evidence note (2026-12-16).** Dated record kept as written; it may describe states that have since changed. Canonical current documentation: [`../README.md`](../README.md).

> 2026-12-15, lane `p3-corpus` (base `9d9e5f6`). Fixed corpus of 12 real public HTML pages +
> measurement of tokens of the raw HTML vs the default compact `ax_snapshot`, by 4 counters. Criterion
> §12-3/P3-09: **median ≥80% fewer tokens than the HTML** on the corpus — **criterion met on the fixed
> corpus** (median `o200k_base` 92.30%), with caveats §6. EN ids; no secret/PII.

## 1. Method and declared target model (LA-P0-03)

| Item | Definition |
|---|---|
| Corpus | 12 public HTML files fixed in `rust/crates/browse-relay/tests/fixtures/ax_corpus/*.html` + `manifest.json` (URL, date `2026-12-15`, title, bytes, sha256, category, license note, expected counts). Total 2,047,641 bytes. |
| AX measured | **Default compact** `ax_snapshot` from the relay (no overrides: `maxItems=200`, `maxTokens=2000`, `includeBounds=true`), real headless Chrome pinned via `spawn_raptor`, 1 Raptor navigating the 12 pages of the largest/current HTML served over HTTP **loopback** by the test, with header `Content-Security-Policy: default-src 'none'` (no external asset/script loads: offline/deterministic test; the DOM is the fixed static HTML, no external CSS/JS). |
| Counters | (a) `chars4 = ceil(chars/4)` (current production heuristic); (b) `tiktoken-rs 0.5.9` `o200k_base` (`encode_ordinary`, no special token); (c) `tiktoken-rs` `cl100k_base` (idem); (d) HF `tokenizers` (Python) with public `tokenizer.json` Xenova/gpt2 (`add_special_tokens=False`): commit `bf2c7f02e0b826c60d03af341171bde20893da66`, sha256 `cda20b8ca044949aa07ac4078420c80d1a57139d5f9f33700e46fb2d891e7c66`, 2,107,653 bytes, vocab 50,257. Python versions: `tiktoken 0.14.0`, `tokenizers 0.23.3` (venv `/tmp/opencode/venv-p3-corpus`). |
| **Target model (provisional)** | Reference **GPT-4o `o200k_base`**. DeepSeek V4.1 Flash 1214 (the workspace's operational model) **does not expose a public tokenizer** located in this measurement — no DeepSeek number is claimed from here. The final multi-model decision belongs to the operator/client (OpenCode runs several models); if the target changes, re-measure with that model's tokenizer (LA-P0-03). |
| Reduction | `1 − tokens_ax / tokens_html` per page and per counter. Median = statistical median (n=12: mean of the 2 central values). p95 = nearest-rank `ceil(0.95·n)`. |
| `chars/4` error | `|chars4 − o200k| / o200k × 100` per page, separately for HTML and for AX; median/p95 reported. |
| Cross-check | Rust test (below) checks sha256/bytes of each fixture vs the manifest, **exact** HTML counts (tolerance 0) and AX counts vs the manifest with documented tolerance of **5%** (bounds/layout); in the measured runs both AX dumps were byte-identical. Python counts (`tiktoken`) of the same AX texts match the Rust ones (`tiktoken-rs`) on the 3 common counters. |
| Named test | `browse-relay/tests/token_budget.rs::token_budget_ax_corpus_median_reduction_on_real_headless_chrome` — asserts median `o200k_base` ≥80%. |

## 2. Corpus (`manifest.json` is the source; full sha there)

| slug | category | title | bytes | source URL |
|---|---|---|---:|---|
| wikipedia-web-scraping | article/wiki | Web scraping - Wikipedia | 249156 | https://en.wikipedia.org/wiki/Web_scraping |
| wikipedia-http-status-codes | table/list | List of HTTP status codes - Wikipedia | 419504 | https://en.wikipedia.org/wiki/List_of_HTTP_status_codes |
| mdn-input-element | docs/form | `<input>` HTML input element - HTML \| MDN | 310040 | https://developer.mozilla.org/en-US/docs/Web/HTML/Reference/Elements/input |
| mdn-your-first-form | docs/form | Your first form - Learn web development \| MDN | 208019 | https://developer.mozilla.org/en-US/docs/Learn_web_development/Extensions/Forms/Your_first_form |
| python-json-docs | docs | json — JSON encoder and decoder — Python 3.15.3 documentation | 116296 | https://docs.python.org/3/library/json.html |
| books-to-scrape-index | product/shop-list | All products \| Books to Scrape - Sandbox | 51294 | https://books.toscrape.com/index.html |
| rust-lang-home | product/links | Rust Programming Language | 18595 | https://www.rust-lang.org/ |
| python-org-about | article/institutional | About Python™ \| Python.org | 41293 | https://www.python.org/about/ |
| gnu-make-manual-index | docs/link-list | Top (GNU make) | 29664 | https://www.gnu.org/software/make/manual/html_node/index.html |
| wikipedia-html-form | form/wiki | HTML form - Wikipedia | 154228 | https://en.wikipedia.org/wiki/Form_(HTML) |
| mdn-button-element | docs/form | `<button>` HTML button element - HTML \| MDN | 224224 | https://developer.mozilla.org/en-US/docs/Web/HTML/Reference/Elements/button |
| python-org-downloads | product/downloads | Download Python \| Python.org | 225328 | https://www.python.org/downloads/ |

Exact bytes and full sha256 of each page: `manifest.json` (checked by the test on every run).

Licenses/notes per page are in `manifest.json` (`license_note`: Wikipedia/MDN CC BY-SA per
source; Python/PSF and official sites per source; Books to Scrape = public practice site).
No page has login/cookie/credential; regex email scan on the 12 = 0 (simple scan,
not exhaustive — see §6). Static HTML without external assets (CSS/JS/images not included).

## 3. Per-page measurement (tokens; reduction % vs HTML)

| slug | HTML chars4 | HTML o200k | HTML cl100k | HTML hf_gpt2 | AX chars4 | AX o200k | AX cl100k | AX hf_gpt2 | red% chars4 | red% o200k | red% cl100k | red% hf |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| wikipedia-web-scraping | 62162 | 75355 | 74879 | 92742 | 2175 | 3899 | 3896 | 3786 | 96.50 | 94.83 | 94.80 | 95.92 |
| wikipedia-http-status-codes | 104562 | 132117 | 130753 | 162091 | 2188 | 3869 | 3866 | 3839 | 97.91 | 97.07 | 97.04 | 97.63 |
| mdn-input-element | 77478 | 83767 | 83269 | 136033 | 2170 | 3817 | 3820 | 3714 | 97.20 | 95.44 | 95.41 | 97.27 |
| mdn-your-first-form | 51971 | 55523 | 55109 | 98489 | 2077 | 3738 | 3736 | 3594 | 96.00 | 93.27 | 93.22 | 96.35 |
| python-json-docs | 29037 | 32977 | 32905 | 39325 | 2072 | 3556 | 3532 | 3492 | 92.86 | 89.22 | 89.27 | 91.12 |
| books-to-scrape-index | 12819 | 9939 | 9929 | 34370 | 2049 | 3795 | 3782 | 3689 | 84.02 | 61.82 | 61.91 | 89.27 |
| rust-lang-home | 4614 | 5071 | 5112 | 8205 | 2158 | 3638 | 3648 | 3549 | 53.23 | 28.26 | 28.64 | 56.75 |
| python-org-about | 10323 | 10379 | 10368 | 19390 | 1861 | 3100 | 3064 | 3144 | 81.97 | 70.13 | 70.45 | 83.79 |
| gnu-make-manual-index | 7416 | 9441 | 9423 | 11183 | 2013 | 3387 | 3343 | 3339 | 72.86 | 64.12 | 64.52 | 70.14 |
| wikipedia-html-form | 38467 | 45838 | 45690 | 58419 | 2176 | 3898 | 3895 | 3797 | 94.34 | 91.50 | 91.48 | 93.50 |
| mdn-button-element | 56014 | 60766 | 60327 | 106504 | 2151 | 3748 | 3749 | 3618 | 96.16 | 93.83 | 93.79 | 96.60 |
| python-org-downloads | 56331 | 52099 | 51379 | 115421 | 2106 | 3595 | 3581 | 3526 | 96.26 | 93.10 | 93.03 | 96.95 |

Full source: `tests/fixtures/ax_corpus/measurements.json` (generated by `measure_tokens.py`).

## 4. Summary (n=12)

| counter | median reduction | p95 reduction | min | max |
|---|---:|---:|---:|---:|
| chars4 | 95.17% | 97.91% | 53.23% | 97.91% |
| **o200k_base (target)** | **92.30%** | **97.07%** | 28.26% | 97.07% |
| cl100k_base | 92.25% | 97.04% | 28.64% | 97.04% |
| hf_gpt2 | 94.71% | 97.63% | 56.75% | 97.63% |

Individual pages below 80% in `o200k_base` (recorded, not hidden): `rust-lang-home`
28.26% (18,595 bytes), `books-to-scrape-index` 61.82%, `gnu-make-manual-index` 64.12%,
`python-org-about` 70.13%. The other 8 lie between 89.22% and 97.07%.

## 5. `chars/4` error vs real tokenizer — LA-P0-03 decision / LA-P1-03 trigger

| text | median abs. error | p95 | max |
|---|---:|---:|---:|
| Raw HTML | 10.48% | 28.98% | 28.98% |
| **Compact AX** | **42.88%** | **46.01%** | 46.01% |

- `chars/4` **underestimates** the real AX tokens systematically: the compact line is dense in
  numbers/`@bounds`/refs, with ~2.2 chars/token instead of 4. In practice the default budget
  (`maxTokens=2000` × 4 = 8,000 estimated chars) produces ~8.2–8.7k chars ≈ 3.1–3.9k
  `o200k` tokens — almost twice the nominal "2000 tokens".
- **LA-P1-03 trigger FIRED** for the AX budget: median error 42.88% > 15% (threshold in
  `RESEARCH-ACTIONS.md` LA-P1-03 / `RUST-LLM-AGENTS.md` §5-S3). Recommendation: adopt the real
  tokenizer of the target model (prefer HF `tokenizers` of the target model; `tiktoken-rs` only if the
  confirmed target is OpenAI) for the perception budget, **before** promising a token number to
  clients. In this lane the production budget **does not** change (contract): `chars/4` remains declared
  as a heuristic. For raw HTML the median error (10.48%) would stay below the threshold, but who
  consumes the budget is the AX.

## 6. Limitations, gaps and risks (all)

1. **The reduction measures the truncated default output**, not the full AX tree: large pages have
   `ax_snapshot` cut at 200 items / estimate of 8k chars (`truncated`), so AX stays at
   ~8.6k chars on almost all of them — the high reduction on large pages is partly the cap, not semantic
   pruning. Reported per page in §3.
2. **Small/minimal pages do not reach 80%** (individually they stay at 28–70% in the final corpus).
   In exploratory selection, 3 minimal pages were measured and **discarded from the final selection
   by size/distribution, with the numbers recorded here**: `httpbin.org/forms/post`
   (1,397 bytes; `o200k` reduction −198.80%, AX > HTML), `books.toscrape.com` product
   (9,279 bytes; −15.73%) and `quotes.toscrape.com` (11,064 bytes; −24.36%). That is: the median
   of the criterion **depends on the corpus mix/size**; the final corpus represents real production pages
   (≥18.6 KB), not hand-made minimal pages. Do not promise the 92.30% outside this corpus.
3. **No external assets and no JS/CSS**: the test serves only the HTML with CSP `default-src 'none'`.
   In production, page CSS/JS change layout/bounds and may change visible node names;
   the bounds measured here are without page CSS. Inline scripts also do not execute (CSP).
4. **Reference tokenizer ≠ tokenizer of the model in use**: `o200k_base` is the declared reference;
   DeepSeek 1214 and other OpenCode models have (or do not expose) other tokenizers.
   The `hf_gpt2` cross-check is an old generic BPE (vocab 50,257), useful only as a third
   opinion — note that it inflates the HTML of pages with heavy indentation (e.g.
   `books-to-scrape-index`: HF 34,370 vs o200k 9,939 tokens) and so its reduction diverges.
5. **Small, single-day sample** (12 pages, 2026-12-15): concentrated sources
   (Wikipedia/MDN/Python ×several). Categories without coverage: JS-heavy SPA →, paywall/login,
   OOPIF/iframes, canvas, pages with a giant `<select>`, i18n/CJK (the chars/4 error tends to
   worsen outside EN/PT — not measured).
6. **PII/secret scan is heuristic**: email regex = 0 on the 12 pages and no
   login/cookie was used; public HTMLs may contain public handles/names from the source pages
   (e.g. embedded history/authorship) — treated as public source data, but a
   human review of the fixtures is recommended before redistributing the corpus beyond the test.
7. **License/redistribution**: fixtures are third-party HTML fixed for offline testing, with
   attribution by URL in `manifest.json`; redistribution outside the repo/test requires respecting
   each source's license (§2/`license_note`).
8. `tiktoken-rs 0.5.9` is a dev-dependency of the test only (no new production dependency); the production
   binary carries no tokenizer in this lane.

## 7. Reproduce

```sh
# venv + HF tokenizer (once)
python3 -m venv /tmp/opencode/venv-p3-corpus
/tmp/opencode/venv-p3-corpus/bin/pip install tiktoken tokenizers
mkdir -p /tmp/opencode/p3-corpus-hf
curl -sL -o /tmp/opencode/p3-corpus-hf/gpt2-tokenizer.json \
  https://huggingface.co/Xenova/gpt2/resolve/main/tokenizer.json
sha256sum /tmp/opencode/p3-corpus-hf/gpt2-tokenizer.json   # cda20b8c…891e7c66

# real Chrome test (offline after build; prints the table and asserts the median)
OPENCODE_BROWSER_CHROME=/tmp/opencode/chrome/chrome-linux64/chrome \
TOKEN_BUDGET_DUMP=/tmp/opencode/p3-corpus-logs/ax-dump.json \
cargo test -p browse-relay --test token_budget --locked -- --test-threads=1 --nocapture

# Python/HF cross-check + manifest
/tmp/opencode/venv-p3-corpus/bin/python \
  rust/crates/browse-relay/tests/fixtures/ax_corpus/measure_tokens.py \
  --ax-dump /tmp/opencode/p3-corpus-logs/ax-dump.json \
  --tokenizer-json /tmp/opencode/p3-corpus-hf/gpt2-tokenizer.json \
  --update-manifest
```

Lane gates (logs in `/tmp/opencode/p3-corpus-logs/`): `cargo fmt --all -- --check`;
`cargo clippy -p browse-relay --all-targets --locked -- -D warnings`;
`cargo test -p browse-relay --test token_budget --locked -- --test-threads=1` (pinned real Chrome).
