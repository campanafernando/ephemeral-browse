# Rowser — Perception (Fase 3): AX, SoM, tokens, round-trip, perf e limites

> **Status (2026-12-15, docs @ `803902f` na `rowser-integration`):** `ax_snapshot`, `act` e
> `screenshot{som:true}` estão **integrados atrás da flag Rowser** (default OFF preserva 35 tools
> MCP / protocolo v3) e os critérios do §12-3 foram **medidos**: mediana de tokens, round-trip,
> poda por proptest, p95 de 5k nós, caps, `mode:"aria"` byte-idêntico e limitação OOPIF
> documentada. **A Fase 3 não é declarada fechada**: as medições valem para fixtures/loopback e
> um corpus fixado; gaps em §5. PT-BR, ids EN, sem segredo/PII.
>
> **Gate final @ `803902f` (2026-12-15, target dir novo `/tmp/opencode/target-final3`):** F 0;
> G1 clippy workspace `-D warnings` 0; G2 workspace `--test-threads=1` com Chrome pinado
> **1218 passed / 0 failed / 2 ignored** (88 binários + 14 doc-tests; EXIT 0); `cargo doc
> --workspace --no-deps --locked` 0 com 11 warnings pré-existentes; `cargo bench -p browse-relay
> --bench ax --locked` p50 2,83 / p95 8,01 / p99 9,64 ms; `ax_e2e` O2 p95 **462 ms** (p50 381,
> max 492; n=30) / run anterior 375 ms (debug 613 ms); scan segredo/PII do diff 0 hits reais;
> relay vivo ped 558 intacto. Logs `/tmp/opencode/final-gate-p3/logs/`.
>
> Fontes detalhadas: [`PERCEPTION-TOKENS.md`](PERCEPTION-TOKENS.md) (corpus/tokenizer),
> [`SOM.md`](SOM.md) (SoM), [`TOOLS.md`](TOOLS.md) §4–§5 (contrato das tools),
> [`ROADMAP.md`](ROADMAP.md) §6/§12, [`RESEARCH-ACTIONS.md`](RESEARCH-ACTIONS.md) (LA-P0-03,
> LA-P1-03, RA-PERF-05/PF-P1-08). Reports das lanes (fora do repo):
> `/var/tmp/fefo/ephemeral/rowser-20261215/p3-{core,corpus,som,roundtrip}-report.md`.
>
> Marcadores: **[E]** medido nesta fase · **[C]** lido no código/docs · **[P]** proposta/limiar,
> não é medição.

## 1. Contrato e uso

### 1.1 `ax_snapshot` (relay, atrás da flag)

Fonte: `rust/crates/browse-relay/src/rowse.rs` (`AxOptions` `:586`, `collect_ax` `:836`,
`AxSnapshotTool` `:1007`).

| Arg | Default | Limite | Comportamento |
|---|---|---|---|
| `tab` | obrigatório | — | aba Raptor/relay; resolvida pelo driver da aba. |
| `mode` | `compact` | `compact` \| `aria` \| `ax` | `compact` = linhas de texto; `ax` = JSON estruturado; `aria` = **delega** à tool `snapshot` registrada com `mode:"aria"`. |
| `interactive` | `false` | bool | mantém só roles acionáveis (`AX_INTERACTIVE_ROLES` `:621`: button, link, textbox, searchbox, combobox, listbox, checkbox, radio, switch, slider, spinbutton, menuitem, menuitemcheckbox, menuitemradio, tab, option). |
| `find` | — | texto | mantém nós cujo **role ou name** contém o texto, case-insensitive. |
| `depth` | — | ≥0 | profundidade AX calculada por BFS **só quando** o filtro é usado (`ax_depths` `:700`). |
| `maxItems` | `200` | `1..1000` | corta com `truncated` (nunca despeja HTML cru). |
| `includeBounds` | `true` | bool | `DOM.getBoxModel` por nó mantido, fallback `DOM.getContentQuads`, em janela de **16** chamadas concorrentes (`AX_BOUNDS_CONCURRENCY` `:641`, `buffered` preserva ordem). |
| `maxTokens` | `2000` | `100..20000` | heurística declarada **`chars/4`** (`maxTokens*4` chars, `:874`): é estimativa, não tokenizer real. |

- Saída `compact`: `- e12 button "Save" [disabled] @x,y WxH` (`render_ax_compact` `:928`).
- Saída `ax`: `{nodes:[{ref, backend_node_id, role, name, state, bounds?}], count, truncated}`
  (`render_ax_json`); `output_schema` descreve só esse objeto (LA-P0-01). `compact`/`aria` são
  texto puro, sem `structuredContent`.
- **Não existem** `within` nem `diff` nesta entrega: fora do schema atual; não prometer.
- `value` **não** é campo do `AxNode` (`:651-660`): nunca é coletado nem emitido.

### 1.2 Refs `eN`, cache por aba e TOCTOU

- Cada `ax_snapshot` **cunha refs novas** `e1..eN` e substitui inteiro o cache da aba
  (`store_ax_refs` `:1108`): `ref -> (backend_node_id, role)` + geração + documento principal em
  que foram cunhadas (`AxRefCache` `:1093`).
- `act` resolve `ref` **só** contra o último `ax_snapshot` daquela aba (`lookup_ax_ref` `:1117`);
  ref de snapshot truncado/antigo → erro claro pedindo novo snapshot.
- Nó sem `backend_node_id` não entra no cache (não é acionável por `act`).
- Antes de despachar, `act` recheca `DOM.describeNode` no backend id (`:1309`): nó detached,
  substituído, ou documento novo → erro `stale`/`Unknown ax ref`, **nada é despachado** (TOCTOU).

### 1.3 `act` (relay, atrás da flag, P3-07)

Fonte: `rowse.rs` §act (`:1077`+), `act` spec `:2183`.

- Alvo: **só** `ref` (`eN`) e/ou `backend_node_id`; os dois juntos precisam **concordar**. Sem
  `selector`, sem `x/y`, sem JS, sem `secret_ref`.
- Ações: `click` (clickCount/double, modifiers, position, force), `dblclick`, `fill`/`setValue`
  (select escolhe opção; checkbox/radio aceitam `checked`), `type` (delay/submit opcionais),
  `press`/`key`, `hover`, `select`, `scroll` (wheel sobre o nó ou `to`), `scrollIntoView`, `focus`.
- Texto digitado é texto do chamador: **nunca ecoado** no resultado/erro/log; nada entra no
  registry de segredo da aba (segredo continua só em `vault_fill`/`fill_secret`/`vault_totp`).
- Scripts enviados são funções fixas via `Runtime.callFunctionOn` em isolated world do nó; nunca
  CSS derivado de nome/id da página, nunca JS do chamador.
- Limites: frame principal (OOPIF pode falhar), refs `aria` não resolvem, sem hit-test, sem
  upload/drag/dialog.

### 1.4 `screenshot{som:true}` (capture, atrás da flag, P3-08)

Fonte: [`SOM.md`](SOM.md); `rust/crates/browse-capture/src/som.rs` + `screenshot.rs`.

- É **opção** da tool `screenshot` (default `false`), **não** tool nova: `browse-capture::tools()`
  continua 11; contagens do relay intactas.
- Só **viewport PNG** (recusa jpeg/webp, fullPage, clip, ref/selector); incompatível com `labels`.
- Overlay numerado desenhado no PNG em Rust + mapa
  `som: [{n, backend_node_id, role, name, bounds}]` (numeração 1..N, cap `MAX_NUMBERS=80`,
  nome ≤80 chars, bounds viewport CSS). Só `role`/`name`/`backendDOMNodeId` são lidos do AX;
  `value`/`valueText` nunca.
- **Nunca é percepção primária**: `snapshot`/`ax_snapshot` continuam o caminho principal; SoM é
  auxílio visual sob demanda.
- B10 primeiro: `refuse_if_password_revealed` é a primeira chamada antes de args/captura/AX
  (`screenshot.rs:239`), então campo revelado → erro genérico, **sem imagem e sem mapa**.

### 1.5 `snapshot` atual preservado

`mode:"aria"` é byte-idêntico ao `snapshot` atual (§3.6); a tool `snapshot` não foi alterada.

## 2. Segurança

- **`value` nunca coletado/emitido:** a projeção AX carrega ref/backend id/role/name(≤100)/state/
  bounds. Descendentes `StaticText`/`InlineTextBox` sob roles que carregam valor
  (`textbox`, `searchbox`, `combobox`, `spinbutton`, `slider`) são podados (`ax_value_text_nodes`
  `:738`) porque o Chrome espelha o valor do input neles. Canários em campo real são assertados
  ausentes no E2E (`rowse_e2e`, `ax_e2e`).
- **Poda invariante (`prune_ax_nodes` `:780`):** focused **nunca** é podado; role interativa com
  `backendDOMNodeId` **nunca** é podada (mesmo `ignored`, como o contrato manda); `ignored` fora
  disso é descartado; texto espelho de valor é descartado exceto focused/acionável. Nome
  normalizado a 100 chars, nunca esvazia nome não-vazio, char-safe em unicode
  (`normalize_ax_name` `:764`).
- **Proptest determinístico (LCG próprio, 300 árvores):** `ax_props.rs`
  `ax_prune_proptest_invariants` + `ax_prune_edge_cases` (2 testes) verificam foco/acionável/
  role/name preservados e ausência de leitura de `value`.
- **B10 antes de captura/SoM/stream:** `screenshot` (incl. `som`) recusa com senha revelada;
  `stream_b10` (p4-relay) prova frames mascarados fluindo, revelado → nenhum frame publicado, e
  re-mascarado retomando ([`FLARE-AUDIT-TUNNEL.md`](FLARE-AUDIT-TUNNEL.md) §8.2).
- **`act` sem caminho de segredo:** sem `secret_ref`/JS; texto nunca ecoado; lease de escrita
  inclui `act`.
- **Caps fail-closed:** `MAX_AX_NODES` sobre a lista crua antes de processar; `MAX_AX_BYTES`
  sobre a saída projetada dos nós mantidos **antes de serializar**. Erro é prefixo estável
  `ResourceExhausted:` + nome do cap, nunca nó/valor/nome.
- **Sem CSS/JS derivado da página:** filtros usam role/name/estrutura do AX; `act` usa backend id;
  nenhuma expressão JavaScript do chamador é aceita.

## 3. Medições do §12-3 (comando → log → total)

Ambiente comum das lanes: Chrome for Testing 159 headless próprio em
`/tmp/opencode/chrome/chrome-linux64/chrome`, `--test-threads=1`, `CARGO_BUILD_JOBS=2`, target
dir por lane; logs em `/tmp/opencode/p3-*-logs/`.

### 3.1 Corpus real + tokens (P3-09 / LA-P0-03) — `2a20502`

- Corpus fixado **offline**: 12 páginas HTML públicas reais, **2.047.641 bytes**, `manifest.json`
  por página com URL/data/título/bytes/**sha256**/categoria/licença e contagens esperadas. Teste
  confere sha256+bytes a cada run (tolerância 0), contagens HTML exatas, AX tolerância 5%
  documentada. Servidas em loopback com CSP `default-src 'none'` (zero rede externa).
- AX medido: `ax_snapshot` **compacto default** (`maxItems=200`, `maxTokens=2000`,
  `includeBounds=true`) em Chrome real, 1 Raptor via `spawn_raptor`+`navigate`.
- Contadores: `chars4=ceil(chars/4)`; `tiktoken-rs 0.5.9` `o200k_base` e `cl100k_base`
  (`encode_ordinary`); HF `tokenizers` com `Xenova/gpt2` (`tokenizer.json` sha256
  `cda20b8c…891e7c66`). **Modelo-alvo declarado provisório: GPT-4o `o200k_base`**; DeepSeek V4.1
  Flash 1214 não expõe tokenizer público → nenhum número DeepSeek é alegado [P/decisão pendente].
- Resultado n=12 (mediana/p95/mín/máx de redução AX vs HTML):

| contador | mediana | p95 | mín | máx |
|---|---:|---:|---:|---:|
| chars4 | 95,17% | 97,91% | 53,23% | 97,91% |
| **o200k_base (alvo)** | **92,30%** | 97,07% | 28,26% | 97,07% |
| cl100k_base | 92,25% | 97,04% | 28,64% | 97,04% |
| hf_gpt2 | 94,71% | 97,63% | 56,75% | 97,63% |

- Comando: `cargo test -p browse-relay --test token_budget --locked -- --test-threads=1
  --nocapture` → **1 passed / 0 failed** (~20 s), teste nomeado
  `token_budget_ax_corpus_median_reduction_on_real_headless_chrome`; log
  `p3-corpus-logs/token_budget-final.log`. **Revalidado pós-merge com p3-core** (orquestrador,
  mesmo teste ok em `target-p3-core`).
- Critério §12-3/P3-09 (mediana ≥80%, corpus ≥10 páginas): **92,30% ≥ 80% atendido tecnicamente
  neste corpus** [E].
- **4/12 páginas individuais <80%** em o200k (registradas): rust-lang-home 28,26%, books-to-scrape
  61,82%, gnu-make 64,12%, python-org-about 70,13%; as outras 8 ficam 89,22–97,07%. A mediana
  depende do mix/tamanho do corpus (páginas mínimas exploratórias tiveram redução negativa e foram
  descartadas **com números publicados** em [`PERCEPTION-TOKENS.md`](PERCEPTION-TOKENS.md) §6) [E].
- Erro do `chars/4` vs `o200k`: HTML mediana 10,48%; **AX mediana 42,88%** (p95 46,01%) →
  **gatilho LA-P1-03 disparado** (>15%) para o budget de percepção. Budget de produção **não**
  mudou: `chars/4` segue heurística declarada. Detalhe em
  [`PERCEPTION-TOKENS.md`](PERCEPTION-TOKENS.md) §5.

### 3.2 Round-trip de ação (P3-10) — `67d0eb5`

- Teste novo `rust/crates/browse-relay/tests/ax_roundtrip.rs` (`ax_roundtrip`), **1 passed**;
  resultado impresso: **`58/58 = 100,00% ≥ 95%`** (7,48 s). `rowse.rs` não foi tocado (nenhum bug
  real bloqueou).
- Denominador honesto, fixado **antes** de agir a partir do 1º `ax_snapshot`
  (`mode:"ax"`, `interactive:true`, `maxItems:1000`, `maxTokens:20000`, não truncado): role
  interativa + `backend_node_id` + `state` não `disabled` + bounds com width/height > 0 na
  viewport inicial. Log: `discovered=58 planned=58 excluded_no_backend=0 excluded_disabled=0
  excluded_no_box=9 excluded_outside_viewport=0` — os 9 são `<option>` de `<select>` nativos
  fechados (backend presente, sem box; cobertos indiretamente pelo `act select` no pai).
- Por nó: snapshot fresco → `act` com `ref` + `backend_node_id` juntos (concordância validada) →
  verificação no DOM do elemento certo (hits no id esperado; para fill, valor do alvo e do irmão
  inalterado; texto nunca ecoado) → re-snapshot (mesmo backend/role/name, `checked` no state,
  backends únicos).
- Roles medidos (16): button 12/12 · link 6/6 · textbox 5/5 · searchbox 2/2 · spinbutton 2/2 ·
  slider 2/2 · checkbox 4/4 · radio 4/4 · combobox 3/3 · switch 3/3 · tab 3/3 · menuitem 3/3 ·
  menuitemcheckbox 2/2 · menuitemradio 2/2 · option 4/4 · listbox 1/1.
- Probes antes do resultado final: **52/57 = 91,23%**; correções só no teste/fixture
  (echo-check do spin; options custom dentro de `listbox`).

### 3.3 Poda e invariantes (P3-02/P3-11) — `a269f65`

- `ax_props` (proptest determinístico, LCG próprio): **2 passed / 0 failed**, 300 árvores
  aleatórias + edge cases; invariantes focused/acionável/role/name e nunca ler `value`.
- `rowse_tools`: **22 passed / 0 failed** (inclui `ax_snapshot_caps_max_nodes_and_bytes`,
  `ax_snapshot_prune_keeps_focused_and_actionable`).
- Nome normalizado a **100 chars** (`normalize_ax_name`), sem esvaziar nome não-vazio.

### 3.4 Bench / p95 de 5.000 nós (P3-11) — `a269f65` + `e49b9fb`

- Fixture: 5.000 `<button aria-label>` → **5007 nós AX crus** medidos; n=30; percentil
  nearest-rank; `ax_snapshot` default compact + bounds; Chrome real loopback.
- Comando base: `cargo test -p browse-relay --test ax_e2e --locked -- --test-threads=1
  --nocapture ax_bench_p95` → **3 passed** (`ax_aria_is_byte_identical_to_snapshot`,
  `ax_bench_p95_five_thousand_nodes`, `ax_oopif_limitation`).

| Build | p50 | p95 | máx | Nota |
|---|---:|---:|---:|---|
| debug, antes (bounds sequencial) | 899 ms | 1302 ms | 1302 ms | n=20 |
| debug, depois (bounds em janela de 16) | 555 ms | **613 ms** | 618 ms | gate debug |
| test profile O2 (`CARGO_PROFILE_TEST_OPT_LEVEL=2`) | 317 ms | **375 ms** | 387 ms | §12 <500 ms atendido em build otimizado |
| O2 sem bounds (mesma página) | 297 ms | 348 ms | — | bounds ≈20 ms com janela |

- Decomposição (instrumentação temporária, já removida): `getFullAXTree` ≈480–490 ms, dos quais
  **~195 ms só `serde_json` parseando 3,87 MB** em debug; poda ≈30 ms; profundidades ≈12 ms;
  bounds sequenciais ≈180 ms → concorrentes ≈20–30 ms.
- Budget do gate: `P95_BUDGET` = **500 ms** O2 / **1000 ms** debug (documentado no teste). Em
  debug o p95 é 613 ms >500: o §12 só é atendido em build otimizado (375 ms) [E].
- Bench isolado da poda (`benches/ax.rs`, agora `harness=false`, `e49b9fb`):
  `cargo bench -p browse-relay --bench ax --locked` → **n=30 nodes=5000 p50 2,87 ms / p95 9,37 ms
  / p99 15,09 ms / max 15,09 ms (release)**. Em debug via `cargo test --bench ax` deu
  p50 17,72 / p95 21,39 / max 21,89 ms (n=30) — números diferentes por perfil, ambos medidos.

### 3.5 Caps (RA-PERF-05 / PF-P1-08) — `a269f65`

- `MAX_AX_NODES = 20_000` (`rowse.rs:645`) e `MAX_AX_BYTES = 2_000_000` (`:649`), públicos.
- `MAX_AX_NODES` é checado sobre a lista crua de `getFullAXTree` **antes** de qualquer
  processamento; fixture 5k = 5007 nós → folga ~4×.
- `MAX_AX_BYTES` é projetado sobre os nós mantidos **antes de serializar** (forma JSON de
  `mode:"ax"` ≥ linha compacta; bounds no pior caso). Saída default medida: **186 nós / 7.959
  bytes**; com budgets máximos a projeção fica <~400 KB → folga ≥5×. O cap barra árvore
  patológica, não página normal.
- Testes fake: **20.001 nós** → `ResourceExhausted … MAX_AX_NODES`; role de **2 MB** →
  `ResourceExhausted … MAX_AX_BYTES`; fixture normal passa; zero canário nos erros/saídas.

### 3.6 `mode:"aria"` byte-idêntico — `a269f65`

- Chrome real, fixture com texto/link/inputs/textarea + senha e valores canário:
  `ax_snapshot({tab, mode:"aria"})` == `snapshot({tab, mode:"aria"})` **byte a byte**
  (`as_bytes()` iguais); canários `AX-E2E-*-CANARY` ausentes; label `Password` presente.
- `snapshot` não foi alterado (delegação já existente, `rowse.rs:1054`).

### 3.7 OOPIF / iframe (limitação medida) — `a269f65`

- `ax_oopif_limitation` (Chrome real, iframe same-origin in-process):
  `ax_has_iframe=false`, `snapshot_has_iframe=true`, `aria_has_iframe=true`.
- `Accessibility.getFullAXTree` da sessão principal **não inclui** documento de iframe; `snapshot`
  e `mode:"aria"` alcançam. OOPIF verdadeiro (cross-site) não foi medido separado, mas se nem
  iframe in-process aparece no AX, OOPIF fica coberto *a fortiori* pela mesma limitação.
- **Contrato: não prometer cobertura AX de iframe/OOPIF**; é limitação documentada (§12 permite
  "coberto ou limitação documentada").

### 3.8 SoM (P3-08) — `30a189a` (+ doc `dfd7974`)

- Testes: `browse-capture --test som` **6 passed / 0 failed** (5 Chrome real + 1 sem Chrome);
  `--lib` **72 passed**; regressão `browse-capture` **91 passed** (72 lib + 7 blind_guards +
  6 live + 6 som); fmt/clippy 0. Testes nomeados em [`SOM.md`](SOM.md) §5.
- Cobre: overlay realmente desenhado no PNG; mapa número→backend/role/name/bounds estável;
  `som:false`/ausente idêntico ao default; restrições de formato/args; bounds seguem scroll real
  (40 px) e elemento fora do viewport sai do mapa; **B10 recusa com senha revelada** (canário em
  campo real, sem imagem/mapa) e volta ao re-mascarar.
- Limitações: OOPIF (sessão principal), fallback `getContentQuads` não exercitado no Chrome,
  até 80 `DOM.getBoxModel` sequenciais por chamada **sem p95 medido**, cap 80 fixo, tags podem
  sobrepor.

## 4. Status P4 / P5 / research (resumido; detalhes nos docs próprios)

- **P4 relay (`8304a9c`, merge `716a331`):** B10 no stream (`FrameGate`; `stream_b10` 1 passed), `request_flare` ↔
  `HumanControl` unificado (`FlareActor`, token out-of-band; `flare_unified` 1 passed), gate
  `protocol_send` no dispatch com allowlist mínima (`protocol_send_gate` 1 passed), reaper durável
  (`PauseJournal` atômico 0600; `durable_reaper` 2 passed), `expect` do audit removido, `human_control`
  3 passed, `rowse_e2e` 1 passed; crate `rowser-flare` 46, `rowser-stream` lib 20. WebRTC/QUIC **não**
  iniciado. Limites restantes: `execute` aninhado, `GuardedTabDriver`, journal single-host, TTL
  token×pausa, chave/replay em memória → [`FLARE-AUDIT-TUNNEL.md`](FLARE-AUDIT-TUNNEL.md) §8.
- **P5 vault (`2f05c8d`, merge `11ab03b`):** `ScopedSecretRegistry` por `(raptor,tab)` com zeroize/drop e
  `VaultAuditRecord` de campos fechados; `rowser-vault` 61 passed, `audit_ids` 4, `rowse_tools` 20.
  **Wiring pendente** (G1/G2): o caminho vivo ainda usa `HashSet<String>` do `browse-core` e o dispatch
  de fill ainda não emite o audit → [`VAULT-AUDIT.md`](VAULT-AUDIT.md).
- **Research (`4556f9c` + bench `e49b9fb`):** PF-P0-01 baseline medido (`PF-P0-BASELINE.md`:
  `ax_prune` 5k p50 3,037 ms/p95 5,968 ms release); **PF-P0-02 dhat bloqueado** (dhat fora do cache
  offline; só proxy rotulado, nunca chamado de dhat); **P6-01** baseline 1 host Chrome 159
  re-medido, corpus ≥200 sessões **não medido**; P6-02 não iniciado; P6-03 intocado.

## 5. Gaps, limitações e riscos (todos)

1. **Fixtures sintéticas/loopback**: round-trip roda página benigna gerada no teste (sem SPA,
   re-render, navegação, virtualização); a taxa não foi medida na web real.
2. **Corpus e tokenizer**: 12 páginas, 1 dia, fontes concentradas, HTML estático sem CSS/JS;
   mediana depende do mix; `o200k` é alvo provisório; `chars/4` erra 42,88% no AX.
3. **p95 O2 vs debug**: 375 ms O2 atende §12; 613 ms em debug não. Piso é do Chrome/parse CDP,
   fora desta lane. p95 é sensível a carga (outra lane Chrome roda em paralelo; G2 isolado).
4. **Caps são backstop**: `MAX_AX_BYTES` com budgets default/máximos não estoura em página real;
   calibração de cap baixo demais cortaria página legítima.
5. **Poda mantém `ignored` acionável** (invariante do contrato) → ruído possível em página real.
6. **OOPIF/iframe**: fora do AX principal (medido); `act` e SoM herdam a limitação.
7. **SoM**: só viewport PNG, main frame, cap 80, sem p95 de latência (80 bounds sequenciais),
   tags podem sobrepor.
8. **Wiring P5**: registry/audit novos são API pronta, não plugada; bytes de `String` pós-free no
   heap até a troca (`VAULT-AUDIT.md` G1/G2).
9. **P4 riscos**: `execute` aninhado fora do gate, `GuardedTabDriver` delega, journal local, TTL
   token×pausa, chave/replay em memória, B10 custo por frame.
10. **Fase 3 não declara UI/mobile/produto**: SoM é auxiliar; não há superfície visual nova; Fase 7
    segue backlog. Nenhuma fase 0/4/5/6 é declarada fechada por esta documentação.
11. **Contagens intactas**: flag OFF 35 tools MCP (36 registradas, `pdf` Labs); ON 46/47 Labs off/on
    (medidas via `tools/list` real, LA-P0-04) — nenhuma tool nova nesta fase; `screenshot` só ganhou
    o param `som`.

## 6. Próximo passo

1. Decisão do operador/cliente sobre o **modelo-alvo de tokens**; se aceito o gatilho LA-P1-03, lane
   própria para tokenizer real no budget de percepção (HF do alvo preferido).
2. Repetir round-trip e tokens sobre páginas reais com re-render/navegação antes de prometer ≥95%
   fora de loopback; medir p95 do SoM em página densa.
3. G2 isolado da Fase 3 no orquestrador e revisão dos diffs; só então avaliar §12-3 formalmente.
4. Seguir P4/P5/P7 pelos backlog próprios; **não** iniciar Fase 6 (P6-03 intocado).
