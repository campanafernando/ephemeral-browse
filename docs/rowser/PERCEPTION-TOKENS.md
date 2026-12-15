# Rowser — Percepção: tokens (LA-P0-03 / P3-09)

> 2026-12-15, lane `p3-corpus` (base `9d9e5f6`). Corpus fixado de 12 páginas HTML públicas reais +
> medição de tokens do HTML cru vs `ax_snapshot` compacto default, por 4 contadores. Critério
> §12-3/P3-09: **mediana ≥80% menos tokens que o HTML** no corpus — **medida atendida no corpus
> fixado** (mediana `o200k_base` 92,30%), com ressalvas §6. IDs em inglês; PT-BR; sem segredo/PII.

## 1. Método e modelo-alvo declarado (LA-P0-03)

| Item | Definição |
|---|---|
| Corpus | 12 HTMLs públicos fixados em `rust/crates/browse-relay/tests/fixtures/ax_corpus/*.html` + `manifest.json` (URL, data `2026-12-15`, título, bytes, sha256, categoria, nota de licença, contagens esperadas). Total 2.047.641 bytes. |
| AX medido | `ax_snapshot` **compacto default** do relay (sem overrides: `maxItems=200`, `maxTokens=2000`, `includeBounds=true`), Chrome headless real pinado via `spawn_raptor`, 1 Raptor navegando as 12 páginas do maior/atual HTML servido por HTTP **loopback** pelo teste, com header `Content-Security-Policy: default-src 'none'` (nenhum asset/script externo carrega: teste offline/determinístico; DOM é o HTML estático fixado, sem CSS/JS externo). |
| Contadores | (a) `chars4 = ceil(chars/4)` (heurística atual de produção); (b) `tiktoken-rs 0.5.9` `o200k_base` (`encode_ordinary`, sem token especial); (c) `tiktoken-rs` `cl100k_base` (idem); (d) HF `tokenizers` (Python) com `tokenizer.json` público Xenova/gpt2 (`add_special_tokens=False`): commit `bf2c7f02e0b826c60d03af341171bde20893da66`, sha256 `cda20b8ca044949aa07ac4078420c80d1a57139d5f9f33700e46fb2d891e7c66`, 2.107.653 bytes, vocab 50.257. Versões Python: `tiktoken 0.14.0`, `tokenizers 0.23.3` (venv `/tmp/opencode/venv-p3-corpus`). |
| **Modelo-alvo (provisório)** | Referência **GPT-4o `o200k_base`**. O DeepSeek V4.1 Flash 1214 (modelo operacional do workspace) **não expõe tokenizer público** localizado nesta medição — nenhum número DeepSeek é alegado a partir daqui. A decisão final multi-modelo é do operador/cliente (OpenCode roda vários modelos); se o alvo mudar, re-medir com o tokenizer daquele modelo (LA-P0-03). |
| Redução | `1 − tokens_ax / tokens_html` por página e por contador. Mediana = mediana estatística (n=12: média dos 2 centrais). p95 = nearest-rank `ceil(0.95·n)`. |
| Erro do `chars/4` | `|chars4 − o200k| / o200k × 100` por página, separado para HTML e para AX; mediana/p95 reportados. |
| Conferência | Teste Rust (abaixo) confere sha256/bytes de cada fixture vs manifest, contagens HTML **exatas** (tolerância 0) e contagens AX vs manifest com tolerância documentada de **5%** (bounds/layout); nos runs medidos os dois dumps AX foram byte-idênticos. Contagens Python (`tiktoken`) dos mesmos textos AX batem com o Rust (`tiktoken-rs`) nos 3 contadores comuns. |
| Teste nomeado | `browse-relay/tests/token_budget.rs::token_budget_ax_corpus_median_reduction_on_real_headless_chrome` — asserta mediana `o200k_base` ≥80%. |

## 2. Corpus (`manifest.json` é a fonte; sha completo lá)

| slug | categoria | título | bytes | URL fonte |
|---|---|---|---:|---|
| wikipedia-web-scraping | artigo/wiki | Web scraping - Wikipedia | 249156 | https://en.wikipedia.org/wiki/Web_scraping |
| wikipedia-http-status-codes | tabela/lista | List of HTTP status codes - Wikipedia | 419504 | https://en.wikipedia.org/wiki/List_of_HTTP_status_codes |
| mdn-input-element | docs/form | `<input>` HTML input element - HTML \| MDN | 310040 | https://developer.mozilla.org/en-US/docs/Web/HTML/Reference/Elements/input |
| mdn-your-first-form | docs/form | Your first form - Learn web development \| MDN | 208019 | https://developer.mozilla.org/en-US/docs/Learn_web_development/Extensions/Forms/Your_first_form |
| python-json-docs | docs | json — JSON encoder and decoder — Python 3.15.3 documentation | 116296 | https://docs.python.org/3/library/json.html |
| books-to-scrape-index | produto/loja-lista | All products \| Books to Scrape - Sandbox | 51294 | https://books.toscrape.com/index.html |
| rust-lang-home | produto/links | Rust Programming Language | 18595 | https://www.rust-lang.org/ |
| python-org-about | artigo/institucional | About Python™ \| Python.org | 41293 | https://www.python.org/about/ |
| gnu-make-manual-index | docs/lista-links | Top (GNU make) | 29664 | https://www.gnu.org/software/make/manual/html_node/index.html |
| wikipedia-html-form | form/wiki | HTML form - Wikipedia | 154228 | https://en.wikipedia.org/wiki/Form_(HTML) |
| mdn-button-element | docs/form | `<button>` HTML button element - HTML \| MDN | 224224 | https://developer.mozilla.org/en-US/docs/Web/HTML/Reference/Elements/button |
| python-org-downloads | produto/downloads | Download Python \| Python.org | 225328 | https://www.python.org/downloads/ |

Bytes exatos e sha256 completo de cada página: `manifest.json` (conferidos pelo teste a cada run).

Licenças/notas por página estão em `manifest.json` (`license_note`: Wikipedia/MDN CC BY-SA conforme
fonte; Python/PSF e sites oficiais conforme fonte; Books to Scrape = site público de prática).
Nenhuma página tem login/cookie/credencial; scan por regex de e-mail nas 12 = 0 (scan simples,
não exaustivo — ver §6). HTML estático sem assets externos (CSS/JS/imagens não incluídos).

## 3. Medição por página (tokens; redução % vs HTML)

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

Fonte completa: `tests/fixtures/ax_corpus/measurements.json` (gerado por `measure_tokens.py`).

## 4. Resumo (n=12)

| contador | mediana redução | p95 redução | mín | máx |
|---|---:|---:|---:|---:|
| chars4 | 95,17% | 97,91% | 53,23% | 97,91% |
| **o200k_base (alvo)** | **92,30%** | **97,07%** | 28,26% | 97,07% |
| cl100k_base | 92,25% | 97,04% | 28,64% | 97,04% |
| hf_gpt2 | 94,71% | 97,63% | 56,75% | 97,63% |

Páginas individuais abaixo de 80% em `o200k_base` (registradas, não escondidas): `rust-lang-home`
28,26% (18.595 bytes), `books-to-scrape-index` 61,82%, `gnu-make-manual-index` 64,12%,
`python-org-about` 70,13%. As outras 8 ficam entre 89,22% e 97,07%.

## 5. Erro do `chars/4` vs tokenizer real — decisão LA-P0-03 / gatilho LA-P1-03

| texto | mediana do erro abs. | p95 | máx |
|---|---:|---:|---:|
| HTML cru | 10,48% | 28,98% | 28,98% |
| **AX compacto** | **42,88%** | **46,01%** | 46,01% |

- O `chars/4` **subestima** os tokens reais do AX sistematicamente: a linha compacta é densa em
  números/`@bounds`/refs, com ~2,2 chars/token em vez de 4. Na prática o budget default
  (`maxTokens=2000` × 4 = 8.000 chars estimados) produz ~8,2–8,7k chars ≈ 3,1–3,9k tokens
  `o200k` — quase o dobro do “2000 tokens” nominais.
- **Gatilho LA-P1-03 DISPARADO** para o budget de AX: erro mediano 42,88% > 15% (limiar de
  `RESEARCH-ACTIONS.md` LA-P1-03 / `RUST-LLM-AGENTS.md` §5-S3). Recomendação: adotar tokenizer
  real do modelo-alvo (preferir HF `tokenizers` do modelo-alvo; `tiktoken-rs` só se o alvo
  confirmado for OpenAI) para o budget de percepção, **antes** de prometer número de tokens a
  clientes. Nesta lane o budget de produção **não** muda (contrato): `chars/4` segue declarado
  como heurística. Para o HTML cru o erro mediano (10,48%) ficaria abaixo do limiar, mas quem
  consome o budget é o AX.

## 6. Limitações, gaps e riscos (todos)

1. **A redução mede a saída truncada do default**, não a árvore AX completa: páginas grandes têm
   `ax_snapshot` cortado em 200 itens / estimativa de 8k chars (`truncated`), então AX fica em
   ~8,6k chars em quase todas — a redução alta nas páginas grandes é em parte o cap, não poda
   semântica. Reportado por página na §3.
2. **Páginas pequenas/minimais não atingem 80%** (individualmente ficam em 28–70% no corpus
   final). Na seleção exploratória, 3 páginas mínimas foram medidas e **descartadas da seleção
   final por tamanho/distribuição, com os números aqui registrados**: `httpbin.org/forms/post`
   (1.397 bytes; redução `o200k` −198,80%, AX > HTML), `books.toscrape.com` produto
   (9.279 bytes; −15,73%) e `quotes.toscrape.com` (11.064 bytes; −24,36%). Ou seja: a mediana
   do critério **depende do mix/tamanho do corpus**; o corpus final representa páginas reais de
   produção (≥18,6 KB), não páginas mínimas artesanais. Não prometer os 92,30% fora deste corpus.
3. **Sem assets externos e sem JS/CSS**: o teste serve só o HTML com CSP `default-src 'none'`.
   Em produção, CSS/JS da página mudam layout/bounds e podem mudar nomes de nós visíveis;
   os bounds medidos aqui são sem CSS de página. Scripts inline também não executam (CSP).
4. **Tokenizer de referência ≠ tokenizer do modelo em uso**: `o200k_base` é a referência
   declarada; DeepSeek 1214 e outros modelos do OpenCode têm (ou não expõem) outros tokenizers.
   O cross-check `hf_gpt2` é um BPE genérico antigo (vocab 50.257), útil só como terceira
   opinião — note que ele infla o HTML de páginas com muita indentação (ex.
   `books-to-scrape-index`: HF 34.370 vs o200k 9.939 tokens) e por isso sua redução diverge.
5. **Amostra pequena e de um dia** (12 páginas, 2026-12-15): fontes concentradas
   (Wikipedia/MDN/Python ×várias). Categorias sem cobertura: →SPA pesado em JS, paywall/login,
   OOPIF/iframes, canvas, páginas com `<select>` gigante, i18n/CJK (o erro do chars/4 tende a
   piorar fora de EN/PT — não medido).
6. **Scan de PII/segredo é heurístico**: regex de e-mail = 0 nas 12 páginas e nenhum
   login/cookie foi usado; HTMLs públicos podem conter handles/nomes públicos das páginas
   fonte (ex.: histórico/autoria embutido) — tratado como dado público da fonte, mas uma
   revisão humana das fixtures é recomendável antes de redistribuir o corpus além do teste.
7. **Licença/redistribuição**: fixtures são HTML de terceiros fixados para teste offline, com
   atribuição por URL em `manifest.json`; redistribuição fora do repo/teste exige respeitar a
   licença de cada fonte (§2/`license_note`).
8. `tiktoken-rs 0.5.9` é dev-dependency só do teste (nenhuma dep de produção nova); o binário
   de produção não carrega tokenizer nesta lane.

## 7. Reproduzir

```sh
# venv + tokenizer HF (uma vez)
python3 -m venv /tmp/opencode/venv-p3-corpus
/tmp/opencode/venv-p3-corpus/bin/pip install tiktoken tokenizers
mkdir -p /tmp/opencode/p3-corpus-hf
curl -sL -o /tmp/opencode/p3-corpus-hf/gpt2-tokenizer.json \
  https://huggingface.co/Xenova/gpt2/resolve/main/tokenizer.json
sha256sum /tmp/opencode/p3-corpus-hf/gpt2-tokenizer.json   # cda20b8c…891e7c66

# teste Chrome real (offline após build; imprime a tabela e asserta a mediana)
OPENCODE_BROWSER_CHROME=/tmp/opencode/chrome/chrome-linux64/chrome \
TOKEN_BUDGET_DUMP=/tmp/opencode/p3-corpus-logs/ax-dump.json \
cargo test -p browse-relay --test token_budget --locked -- --test-threads=1 --nocapture

# cross-check Python/HF + manifest
/tmp/opencode/venv-p3-corpus/bin/python \
  rust/crates/browse-relay/tests/fixtures/ax_corpus/measure_tokens.py \
  --ax-dump /tmp/opencode/p3-corpus-logs/ax-dump.json \
  --tokenizer-json /tmp/opencode/p3-corpus-hf/gpt2-tokenizer.json \
  --update-manifest
```

Gates da lane (logs em `/tmp/opencode/p3-corpus-logs/`): `cargo fmt --all -- --check`;
`cargo clippy -p browse-relay --all-targets --locked -- -D warnings`;
`cargo test -p browse-relay --test token_budget --locked -- --test-threads=1` (Chrome real pinado).
