# Rowser — Síntese cruzada das pesquisas Rust/engine/stream (decisões, ADRs, status real × proposta)

> Consolidação `research-docs` (2026-12-15). Fontes primárias:
> (1) `rust-research-report.md` — styleguides, paralelismo pesado, Rust no browser (fases 1–5);
> (2) `stream-research.md` — transporte de render/input e HumanControl nativo;
> (3) `rust-engines-research.md` — engines/FFI/automação/headless;
> (4) `rust-style-streaming-research.md` — style/API, streaming/backpressure, CPU-bound, memória/zero-copy;
> (5) `rust-perf-lowlevel-research.md` — perf extrema/layout/baixo nível (código @ `6610597`);
> (6) `rust-llm-agents-research.md` — Rust+LLMs/agentes/MCP/tokens/credenciais (código @ `6610597`).
> Notas consolidadas neste conjunto: `RUST-ENGINES.md`, `RUST-STYLE-STREAMING.md`,
> `RUST-PERF-LOWLEVEL.md`, `RUST-LLM-AGENTS.md`;
> backlog executável: `RESEARCH-ACTIONS.md`. Base de código verificada:
> worktree `research-docs` @ `0e3ce14` (merge P0-R4 com lanes p5/hunt/act/imprint);
> pesquisas 5–6 lidas @ `6610597` (ver §1A) — **nenhum item PF-*/LA-* aplicado**.
>
> **Marcadores desta síntese** (uniformes; atenção à remapeação):
> **[E]** evidência externa/medida em fonte lida · **[C]** código/doc local verificado ·
> **[P]** proposta/julgamento (não é fato nem medição).
> Em `rust-research-report.md`, `[V]` = verificado em fonte primária e `[E]` = **estimativa**;
> na remapeação para esta síntese, `[V]`→`[E]` e `[E]`-estimativa→`[P]`.
> Em (2)/(3)/(4), `[E]/[C]/[P]` já coincidem com esta síntese.
>
> **Regra de leitura**: “Aplicado” só com [C] no código @ `0e3ce14` (ou branch nomeada
> quando o crate ainda não foi mergeado). Todo o resto é **proposta** até existir teste/
> medição anexada. Nenhum prazo é prometido por esta nota.

## 1. O que as 4 pesquisas concordam (núcleo travado)

| Decisão | Fontes | Estado |
|---|---|---|
| Chromium headless pinado + processo-por-Raptor + `browse-cdp` próprio + extensão v3/35 tools default OFF são a produção-alvo das fases 0–5; nenhuma engine Rust substitui hoje | (3) §1/§4, (1) §3, (4) §1 | **Aplicado [C]** — é a base atual; ver §4 |
| Ação humana é ator nativo do motor (`HumanControl`/`SessionLease`, take over/release, mesmo pipeline render/input/Flank/pausa), não “transmissão” externa; `captcha-drag` é ponte temporária | (2) ADR-1, ADDENDUM §7.2 | **Decidido [C]** (decisão do operador); protótipo em branch separada, integração pendente |
| Transporte v1 = WS binário JPEG + ack de cliente + janela de crédito + crop no servidor por padrão; WebRTC só com gatilho medido | (2) ADR-2/§1.3, (4) §3.5 | **Protótipo [C]** em `rowser-stream`; merge/relay pendentes |
| Backpressure obrigatório: canal limitado em toda borda de evento de browser; `watch` = estado latest-only, `mpsc` = comandos, `broadcast` = fan-out pequeno com `Lagged` tratado; `unbounded_channel` de evento de browser é proibido | (1) §2.4, (4) §3.4, (2) §6 | **Parcial [C]**: aplicado nos crates novos e no protótipo de stream; **pendente no caminho CDP** (§5) |
| Ator por Raptor dono da sessão CDP; Pack/Hunt com concorrência estruturada (`JoinSet`/`Barrier`/semáforos RAII); cancelamento em árvore; irmãos nunca pausam por um Flare | (1) §2.1–2.3, (4) §3.2 | **Aplicado [C]** em `rowser-raptor`/`rowser-pack` (com cancel token próprio, sem `tokio-util`) |
| CPU-bound fora da worker Tokio (`spawn_blocking`/thread dedicada); Rayon só com bench ≥1,3× e pool dedicado; nunca `par_iter` direto em `async` | (1) §2.2, (4) §4 | **Parcial [C]**: fronteira existe (imagem/ffmpeg/QuickJS); base64 screencast/HITL pendente; Rayon **não** é dependência |
| Memória é recurso contabilizado: caps por estrutura (`MAX_*`), reserva RAII por Hunt/Raptor e erro tipado em vez de OOM; `Arc<Vec<u8>>` para JPEG imutável, `Bytes` só onde há fatiamento | (1) §2.5, (4) §5 | **Parcial [C]**: caps de imprint/QuickJS e `Arc<Vec<u8>>` existem; `MAX_AX_BYTES` e pool RAII **propostos** |
| Percepção por AXTree + `backendNodeId`, poda, sem `value` de campo secreto; ação estável por nó, nunca CSS derivado de nome/id da página | (1) §3.3/§4-F3, (3) §3 fase 3 | **Aplicado atrás de flag [C]** (`ax_snapshot` + `act` P3-07) |
| Imprint honesto: cookies `Storage.*` (CHIPS/partitionKey), localStorage via script, IndexedDB completo **ou** `PartialCapture` explícito — nunca parcial silencioso | (1) §4-F2, (3) §3 fase 2 | **Aplicado atrás de flag [C]** (store atômico 0600 + declaração parcial; IDB real pendente) |
| Vault independente de engine: `vault://`, capability/lease/replay, fill cego, `zeroize`; nenhuma engine avaliada substitui cofre/lease | (3) §3 fase 5, (1) §4-F5 | **Aplicado atrás de flag [C]** (P5-02/04/05 mergeados; ver §4) |
| Fase 6 (`//content`/CEF/Servo/…) só com os 3 gatilhos objetivos + 1,5–2 FTE C++ + **P6-03 go/no-go do operador**; Chromium Rust in-tree não dispensa fork | (3) §4, (1) §3.4, `ARCHITECTURE.md` §4 | **Gate fechado [C]**: não iniciado; P6-01/P6-02 são medição/spike, não engine |
| Style mecânico: edition 2024, `rustfmt` único, lints core em deny, `thiserror` em lib/`anyhow` na borda, `#[expect(reason)]`, `non_exhaustive` + `# Errors` em API pública | (1) §1, (4) §2 | **Parcial [C]**: edition/rustfmt/lints core feitos (P0-R4); MSRV/`non_exhaustive`/`# Errors` pendentes |

Divergências entre pesquisas (resolvidas aqui, não reabertas):

- **Token budget do crop**: (2) propõe piso ~46 ms por `captureScreenshot{clip}` ⇒
  crop ~15–20 fps [E]; (4) §3.5 recomenda manter o pipeline com `FrameHub` latest-only.
  Compatível: crop é modo de privacidade/fluidez limitada; `view=full` (screencast) é o
  modo fluido. Nenhuma das duas promete 60 fps em crop.
- **Ack como crédito**: (2) desenha ack+janela como crédito fim-a-fim [P]; (4) ADR-12
  propõe tratar ack atual como auditoria/latência até o teste de caos exigir crédito
  real [P]. **Decisão desta síntese**: implementar primeiro contadores/drop policy
  (P0-5); crédito bloqueante só se o teste de caos/backpressure falhar sem ele.
- **`max_width` do rustfmt**: guia Rust = 100 [E]; P0-R4 pinou 160 após medir churn
  (5118 hunks a 100 × 1740 a 160+Max) [C]. Vale o pinado medido; revisitar só com
  medição nova (RA-STYLE-02).
- **Pin `1.99.1` × MSRV**: P0-R4 pinou toolchain 1.99.1 [C]; (4) observa stable
  1.100.1 em 2026-12-15 e recomenda declarar MSRV em vez de fixar latest [E/P].
  Pendência: declarar `rust-version` e testar nela; o pin atual é provisório (RA-STYLE-01).

## 1A. Pesquisas 5–6 (perf/low-level e LLM/agents/MCP) — consolidadas @ `6610597`

Consolidação `research2-docs` (2026-12-15) das notas [`RUST-PERF-LOWLEVEL.md`](RUST-PERF-LOWLEVEL.md)
(343 linhas úteis; backlog `PF-*` em `RESEARCH-ACTIONS.md` §6) e
[`RUST-LLM-AGENTS.md`](RUST-LLM-AGENTS.md) (445 linhas; backlog `LA-*`, spikes S1–S7,
em §8). Código lido nas duas: `rowser-integration` @ `6610597` [C]; fontes externas
acessadas em 2026-12-15 nas tabelas §9 das notas [E]. **Status real: nada de PF-*/LA-*
aplicado, nenhum bench/spike rodado nesta consolidação** — tudo abaixo é decisão/
proposta [P] sobre [E]/[C] até a medição da própria tarefa.

| Eixo | Achado aplicável ao Rowser | Decisão (não reabrir sem medição) |
|---|---|---|
| Perf: gargalo | Piso de `captureScreenshot` ~46 ms p50 e input CDP p50 16,64 ms [E]; HumanControl p95 54–71 ms vs gate 250 ms [C]. Backend Rust/JSON não é o gargalo | Medir antes de trocar: baseline criterion 5 hotspots + histograma p99 (PF-P0-01) e dhat frame/drag/AX (PF-P0-02) precedem alocador/SIMD/unsafe/io_uring |
| Perf: cópias | Cadeia `text.to_string()` → `Value` parse → `params.cloned()` → base64 decode → `encode_frame` copia JPEG; `broadcast` de `CdpEvent{Value}` clona por subscriber [C] | Cortes seguros sem `unsafe`: PF-P1-01 (parse `&text`/mover `params`), PF-P1-02 (`Arc<Value>` fan-out O(1)), PF-P1-03 (`BytesMut`+prefixo), PF-P1-04 (base64 HITL fora da worker) — cada um com dhat/p99 |
| Perf: build/alocador | Release já LTO fat+codegen-units 1+panic abort+strip; workspace em `opt-level="z"` (deps quentes em 3) [C]; o gargalo de RSS é o Chrome por Raptor, não o alocador do relay [C] | `opt-level=3` por pacote quente (PF-P1-05) e alocador global (PF-P1-06) só com ≥1,1×/−10% medidos; `Arc<Vec<u8>>` JPEG segue correto, `Bytes` só com fatiamento; `std::simd` nightly em 2026 [E], SIMD custom onde `base64`/`sha2`/`png` já cobrem = desperdício; io_uring bloqueado por seccomp default [E] |
| LLM/MCP: plataforma | Server próprio stdio 2 eras + skills SEP-2640 + instalador opencode/Claude/Codex já é a superfície única [C]; sem HTTP/OAuth; contagens 35/36 e 47/46 **medidas** via `tools/list` real `all` (LA-P0-04, `c00ac0f`; `plain` tem menos, não medida) | **Manter o server próprio** (LA-P0-05); Rig/Swarms/`llm` não substituem opencode+FEFO (Rowser é ferramenta MCP, não o loop do agente) [P]. Spikes isolados `rmcp` 3.14.0 (LA-P1-01/S1) e `rust-mcp-sdk` 2.1.1 (LA-P1-02/S2): escolher 0 ou 1 SDK HTTP, nunca os dois, só com paridade LA-P0-04/S7 |
| LLM/MCP: contrato | **LA-P0-01 aplicado** (`outputSchema` nos 3 tools, `c00ac0f`); **LA-P0-02 auditado** (tool errors já `isError:true`); **LA-P0-04 medido** (`tools/list` 35/36/46/47 via stdio `all`); **LA-P0-03 medido @ `2a20502`** (corpus 12 páginas, alvo provisório `o200k`; redução mediana 92,30%; erro `chars/4` AX 42,88%) — `maxTokens*4` segue até decisão do alvo ([`PERCEPTION-TOKENS.md`](PERCEPTION-TOKENS.md)) | LA-P0-03 medido; tokenizer real (**LA-P1-03**) **gatilho disparado** (>15%) — só com modelo-alvo decidido e p95 <~1% do snapshot; `rstructor` só harness derive (LA-P1-04); gateway só multi-provider+redação (LA-P1-05/S6) |
| LLM/MCP: nunca | LangDB→vLLora ELv2≠OSI, cache semântico incompatível com segredo/dado de página [E]; Candle/mistral.rs são engine de inferência, não browser [E]; sampling/roots/logging deprecated (SEP-2577) [E] | LA-P2-*: nunca furar P6-03, nunca trocar 35 default/flag OFF, nunca chave de provedor LLM em contexto/log, nunca cache semântico com dado de página; Candle/mistral fora do browser sem caso offline medido |

Mapa aplicado × pendente (atualizado; supersede retratos @ `0e3ce14`/`3cc43c1` onde divergirem):

- **Aplicado [C] (manter, conferido nos docs atuais @ `4269f50`/`6610597`):**
  RA-STREAM-01/02/03/04/06 (`f4312f1`) e RA-STREAM-06 mantido; **RA-STREAM-07 aplicado**
  (`StreamMetrics`, `1f7f178`); **RA-STREAM-05 parcial** (`browse-cdp` network/console
  bounded + drop counters; `browse-bidi/src/capture.rs` unbounded segue **pendente**,
  fora do escopo da lane — não promover a aplicado); P6-01 baseline (`e87932d`).
- **Pendente PF [P]:** PF-P0-01/02 (baseline+dhat), PF-P1-01..08, PF-P2-01..08 —
  ver §5 e `RESEARCH-ACTIONS.md` §6. Sobreposições com RA-PERF-01/02/05 fecham com
  a mesma medição (uma evidência, dois IDs).
- **Pendente LA [P]:** LA-P0-01..05, LA-P1-01..06 (spikes S1/S2/S4/S5/S6 + tokenizer
  S3), LA-P2-01..04 (nunca/gatilho externo) — ver §5 e `RESEARCH-ACTIONS.md` §7.

## 2. Adotar agora (sem medição nova de engine/lib)

São decisões de desenho já fechadas pelas pesquisas e baratas de aplicar como regra
de review/lane — “adotar” aqui significa valer como contrato para as próximas lanes,
não que o código já esteja pronto (o estado por item está em §4/§5):

1. **Política de canais (ADR-7)**: toda borda de evento de browser limitada, com
   capacidade justificada + política de descarte + contador ao lado da constante.
   Estado→`watch`, comando→`mpsc` limitado, telemetria→`broadcast` pequeno com
   `Lagged` contado. [de (1) §2.4, (4) §3;
   — ver backlog RA-STREAM-*]
2. **Fronteira CPU (ADR-9)**: CPU > ~1 ms ou I/O bloqueante em `spawn_blocking`/
   thread dedicada; `std::sync::Mutex` só em seção curta sem `.await` (lint
   `await_holding_lock` já deny [C]).
3. **Payload (ADR-8)**: `Arc<Vec<u8>>` para frame imutável; `Value` só para evento
   pequeno; `Bytes`/`BytesMut` só onde houver fatiamento demonstrado.
4. **HumanControl nativo atrás de flag**: manter 35 tools default e protocolo v3
   intactos; `rowser-stream` entra na integração atrás de flag, nunca trocando a
   superfície default. Transporte é detalhe; API/UX falam “assumir/devolver controle”.
5. **Medição P6-01 desenhada já** (corpus + % bloqueadas + Raptors/host), sem iniciar
   engine; spikes S1–S6 isolados e baratos quando houver lane livre [de (3) §4-P0/§5].
6. **Checklist de review** de `RUST-STYLE-STREAMING.md` §2.4 como gate de PR/lane
   (canal limitado? lock cruza await? CPU fora da worker? segredo em Debug?).

## 3. Adiar — com gatilho objetivo (não por entusiasmo)

| Item | Gatilho para abrir | Fonte |
|---|---|---|
| P6-01 formal (medir tells) | desenhar já; formalizar quando houver sessões de produção medidas ou suspeita concreta de bloqueio por tell | (3) §4-P0.4/P1.1, `ROADMAP.md` P6-01 |
| P6-02 (CEF vs `//content` e alternativas) | gatilho 2 medido: >30% sessões bloqueadas por tells **ou** >100 Raptors/host inatingível no orçamento | (3) §4-P1.1/1.2, `ARCHITECTURE.md` §4 |
| Servo como protótipo sério de engine | AX com iframes + ação por nó; passar corpus com Cloudflare; MPL-2.0 aceito | (3) §4-P1.3 |
| Ladybird como candidato | sair do alpha: crashes em queda sustentada, headless/BiDi estável, isolamento por Raptor provado | (3) §4-P1.4 |
| WebRTC no HumanControl | (i) p95 em rede real >250 ms com WS binário, ou (ii) banda móvel > orçamento com corpus real, ou (iii) requisito de vídeo contínuo | (2) ADR-2 |
| Pool Rayon dedicado | bench criterion ≥1,3× mediana sem p95 pior (`jpeg_crop_encode`, `ax_prune`, `imprint_encrypt`, `base64_decode`) | (4) §4.5 |
| `bytes` em todo o frame path | bench `frame_encode` mostrando ≥1 cópia eliminada sem regressão de latência | (4) §5.2/P1-1 |
| Crédito fim-a-fim bloqueante no ack | teste de caos/backpressure falhar com ack consultivo + drop policy | (4) ADR-12, (2) §1.3 |
| `crossbeam`/`flume` | necessidade concreta MPMC ou ponte blocking↔async no mesmo canal | (4) §4.4 |
| Pool de memória RAII por Hunt/Raptor | medir RSS agregado por Hunt em soak; introduzir junto de `MAX_AX_BYTES` | (1) §2.5, (4) §5.3 |
| Lints `pedantic`/`missing_docs`/`unreachable_pub`/`allow_attributes` em bloco | zerar por grupo/crate em onda própria (P0-R4 mediu ~3.340 warnings únicos em lib) | (4) §2.3, relatório P0-R4 |
| chromiumoxide/chromey como driver | só fallback atrás de trait `Engine` se spike S6 provar ganho; features mínimas | (3) §4-P0.2 |
| thirtyfour/fantoccini como driver principal | nunca como principal; só harness de conformidade BiDi/WebDriver | (3) §4-P0.3 |

## 4. Nunca fazer (com o porquê, curto)

1. **Não furar o gate P6-03.** Sem os 3 gatilhos assinados + decisão do operador, não
   se inicia `//content`, CEF-produto, Servo-produto nem fork C++. P6-01/P6-02 são
   medição e spike comparativo — não são a fase 6. [C: `ARCHITECTURE.md` §4,
   `ROADMAP.md` P6-03, `PHASE-HANDOFF.md` §1–§2]
2. **Não trocar Chromium/processo-por-Raptor agora.** Nenhuma alternativa entrega
   fidelidade + AX acionável + Flank provado + HITL hoje; Obscura/Oxi são spike,
   Servo/Ladybird são watch, Blitz/Wry/wasm-bindgen não são engine de agente. [E/P: (3)]
3. **Não adicionar Rayon/`bytes`/canal novo sem medição.** Lib nova sem bench é
   supply surface sem ganho provado; o gate é criterion ≥1,3× ou cópia eliminada. [P: (4)]
4. **Não quebrar a superfície default**: 35 tools, protocolo v3 e flag
   `OPENCODE_BROWSER_ROWSER_TOOLS` default OFF intactos até gate de produto
   explícito. Tool nova entra atrás de flag. [C]
5. **Não usar `unbounded_channel` para evento de browser** nem `tokio::spawn` por
   frame; não bloquear o reader CDP por consumidor lento. [P: (1)(4)]
6. **Não segurar lock através de `.await`**, não compartilhar `Arc<Mutex<State>>`
   como registry global, não fazer `par_iter` na worker Tokio, não usar
   `block_in_place`. [E/P: (1)(4)]
7. **Não fingir completude**: Imprint sem IDB é `PartialCapture` explícito; crop não
   é vídeo contínuo; AX sem `value`; soak fake não mede RSS do Chromium. [C]
8. **Não expor segredo por engine/lib nova**: credenciais próprias de
   Obscura/Oxi/readmes não substituem `vault://`+capability+lease; nada de valor em
   log/Debug/erro/stream. [C]
9. **Não tratar BrowserContext como fronteira de segurança** nem assumir que proxy
   por contexto cobre WebRTC/DNS/preconnect — validar por teste de egresso na
   versão pinada; fallback é processo-por-identidade. [E/P: (1) §3.2, (3) §3 fase 1]
10. **Não iniciar WebRTC/tiles-CODEC novo** sem o gatilho do ADR-2: o gargalo medido
    é captura/ack/crop (~46 ms/clip, input p50 16,6 ms loopback), não codec. [E: (2)]

Recomendações **já aplicadas no código** (verificação @ `0e3ce14`, [C]):

| Área | Aplicado | Evidência |
|---|---|---|
| P0-R4 toolchain/rustfmt/lints core | `rust-toolchain.toml` pin 1.99.1, `rustfmt.toml` 160/Max, `[workspace.lints]` core (`correctness`/`suspicious` deny, `await_holding_*` deny, `perf` warn…) nos 13 crates; fmt global | commit `8d88f86`, merge `0e3ce14`; `rust/Cargo.toml`, `rust/rust-toolchain.toml`, `rust/rustfmt.toml` |
| `rowser-raptor` (P1-06) | ator por Raptor: `mpsc` limitado + `oneshot`, `watch` snapshot/exit, `JoinSet`, cancel pai→filho próprio, zero `Mutex` | `571385d`; `rowser-raptor/src/actor.rs:204-209` |
| `rowser-pack` (P1-07/P1-13) + soak (P1-12) | semáforos RAII 16/32/128, scheduler `JoinSet`/`Barrier`, `CollectAll`/`FailFast`, timeout/drain, telemetria metadata-only; soak curto + failpoints/supervisor | `1cce7ff`, `84c6133` |
| `rowser-stream` bounded/latest-only (**mergeado @ `3cc43c1`**) | `FrameHub` `watch` latest-only, saída 32 `try_send`, pointer `mpsc(8)`+`MoveSlot`, ack 8; evolução stream-evolve: pump por deadline, crop real, grace de desconexão, multi-operador busy/resume, notifier webhook, CLI; tool `human_control` atrás da flag (`659309c`) | merge `659309c`/`3cc43c1` (era branch @ `1abf27f`+`86833c0`); RA-STREAM-07 depois **aplicado** via `StreamMetrics` (`1f7f178`, ver §1A/§5) |
| P0-R3 guard | `browse-script` recusa `eval`/`page.evaluate`/`locator.evaluate`/`query` em aba com registry de segredo, antes do attach, sem valor | `8c63bdb` |
| P1-09 hunt | tool MCP `hunt` atrás de flag sobre o scheduler do pack (validação antes de spawn, cleanup em timeout/partial/failfast) | `26b1b09`, merge `606c540`; `browse-relay/src/rowse.rs` §Hunt |
| P2 store (P2-06/P2-04) | store de imprint atômico 0600, ciphertext-only, sobrevive a restart com chave; IDB não capturado declarado `PartialCapture` explícito | `c7cd575`, merge `467b61a`; `rowse.rs` imprint store |
| P5 vault (P5-02/04/05) | cliente OpenBao KV v2 no crate, capability/lease/replay, adaptador de fill cego | `2b6cc8f`, merge `9584d49` |
| P1-11/processo-por-Raptor, Flank, `act` | extensão recusa browser-level (`Not allowed`) ⇒ processo-por-Raptor; `launch_raptor` tipado sem fallback; `act` por `backendNodeId` com recheck anti-TOCTOU atrás de flag | `a145376`, `38f9559`, `0704832`/`48805e8` |

## 5. Pendente — proposta ainda não aplicada (não contar como feito)

### P0 stream/backpressure hardening (caminho CDP) **[P com presença C]**

**Atualização @ `3cc43c1`:** os itens 1–5 foram **aplicados** em `f4312f1`
(RA-STREAM-01/02/03/04/06: writer bounded 64, fila screencast 2 + ack single task,
base64 `spawn_blocking` >128 KiB, broadcast 512/256, `max_message_size` 128 MiB,
`StreamStats`). O soak RSS 2 min sem consumidor **não foi feito**, então o aceite
numérico de RA-STREAM-02 segue sem medição. Restam pendentes:

6. RA-STREAM-05 **parcial** (`1f7f178` @ `4269f50`): eventos `network`/`console`
   agora bounded em `browse-cdp` com drop counters; resta `browse-bidi/src/capture.rs`
   unbounded de produção (fora do escopo da lane); engine→host QuickJS unbounded —
   `host.rs:115` (manter só com cap de bytes/logs); saída WS do relay —
   `handshake.rs:340`, `link.rs:434` a reauditar por lane RA-STREAM-05 restante.
7. No `rowser-stream` (já mergeado): raiz de RA-STREAM-07 **aplicada** —
   `StreamMetrics` conta drops (`1f7f178`), nunca silencioso; `encode_frame` segue
   backlog de medição (RA-PERF-02 ≡ PF-P1-03).

### P0 style/lint remanescente **[P]**

- `rust-version`/MSRV ausente; pin `1.99.1` provisório sem MSRV declarada.
- `pedantic`, `missing_docs`, `unreachable_pub`, `allow_attributes` não habilitados
  (medidos e diferidos no P0-R4). Restam 4 `#[allow]` documentados (3× `secret.rs`
  de lane ativa + 1× `unused_imports`).
- `#[non_exhaustive]` = 0 e `# Errors` = 0 nos `rowser-*` (grep @ `0e3ce14`).
- Auditoria `unwrap`/`expect` de produção por crate (contagem pré-P0-R4 incluía testes).

### P1 gates de medição/lib **[P]**

- `Bytes`/`BytesMut` no frame path: sem bench `frame_encode` ainda.
- Rayon/crossbeam/flume: sem bench ≥1,3×; nenhuma dependência adicionada (correto).
- `MAX_AX_BYTES`/`MAX_AX_NODES` por aba/snapshot e pool de memória RAII: propostos.
- Criterion baselines (base64, crop JPEG, AX prune, imprint encrypt): propostos.

### Pesquisas 5–6 — PF/LA **[P]** (status @ `4556f9c`/`803902f`: PF-P0-01 medido, PF-P0-02 bloqueado; LA-P0-03 medido, LA-P1-03 gatilho disparado)

- **PF-P0:** baseline 5 hotspots p50/p95/p99/p999 **medido @ `4556f9c`** (`PF-P0-01`:
  [`PF-P0-BASELINE.md`](PF-P0-BASELINE.md); `jpeg_crop_encode` 1280×720 p50 12,28 ms,
  `ax_prune` 5k p50 3,04 ms, `frame_encode` 1 MiB p50 21,41 µs); **PF-P0-02 (dhat) bloqueado**
  (crate fora do cache offline, sem valgrind/heaptrack/perf; proxy de bytes retidos rotulado,
  nunca chamado de dhat) — sem isto, PF-P1-* que depende de alocação não abre. **PF-P1:** cópias do frame
  (PF-P1-01..04), `opt-level=3` pacote quente (PF-P1-05), alocador global medido
  (PF-P1-06), layout AX/header (PF-P1-07), caps AX+RAII (PF-P1-08). **PF-P2:**
  SmallVec/FxHash/sha2-SHA-NI/zerocopy/rkyv/bumpalo/rtrb-memfd/io_uring — só com
  perfil/gatilho; ver `RESEARCH-ACTIONS.md` §6.
- **LA-P0:** LA-P0-01 `outputSchema` **aplicado**, LA-P0-02 **auditado sem mudança**,
  LA-P0-04 **medido** (`tools/list` real 35/36/46/47) e LA-P0-05 **mantido** (`c00ac0f`);
  **LA-P0-03 medido @ `2a20502`** (corpus 12 páginas, alvo provisório `o200k`, mediana 92,30%,
  erro `chars/4` 42,88% no AX; `maxTokens*4` continua até decisão do alvo). **LA-P1:** spikes `rmcp` S1 (LA-P1-01) e `rust-mcp-sdk` S2
  (LA-P1-02, escolher ≤1), tokenizer real (LA-P1-03, **gatilho disparado** >15%, só com alvo decidido), `rstructor`
  harness derive (LA-P1-04), gateway só multi-provider+redação (LA-P1-05), fuzz
  prompt-injection S5 (LA-P1-06). **LA-P2:** nunca Candle/mistral no browser,
  nunca furar P6-03/trocar default/cache semântico/chave em contexto, nada sobre
  sampling/roots/logging deprecated, HTTP remoto só com cliente externo+OAuth;
  ver `RESEARCH-ACTIONS.md` §7.

### Engines/gate **[P]**

- Spikes S1–S6 (Obscura/Oxi/Servo/Ladybird/clientes CDP): **não executados**.
- P6-01 formal e P6-02 (CEF obrigatório no comparativo): **não abertos**; P6-03 intocado.

### HumanControl/stream integração **[C/P]**

- `rowser-stream` fora da árvore de integração: merge + ligação relay/MCP/UX atrás
  de flag pendentes; detector `arkose` ausente; mobile/a11y/SDK/webhook são P1 de
  produto (parte já prototipada na evolução stream-evolve, sem deploy/relay).

## 6. ADRs aplicáveis ao Rowser (consolidação)

Status: **decidido** = vale como contrato; **proposto** = aguarda aceite do
operador/orquestrador antes de virar lint/gate. Nenhum ADR abaixo reabre P6-03.

| ADR | Decisão | Status |
|---|---|---|
| 1 | Ação humana é ator nativo (`HumanControl`/`SessionLease`); transporte é detalhe; `captcha-drag` = ponte temporária | decidido (operador, ADDENDUM §7.2; (2) ADR-1) |
| 2 | Transporte v1 = WS binário JPEG + ack/crédito + crop servidor por padrão; WebRTC só com gatilho medido | decidido ((2) ADR-2); crédito bloqueante = ver ADR-12 |
| 3 | Token/lease: single-use TTL curto, bind `(lease,raptor,tab,origin,challenge,capability)`, ticket rotativo, revogação imediata, auditoria só metadados | decidido ((2) ADR-3) |
| 4 | Estados `running→challenge_detected→paused→human_active→verifying→resumed\|failed/expired`; irmãos nunca pausam | decidido ((2) ADR-4) |
| 5 | Crop é fronteira de privacidade e de fluidez; default `crop`, `full` só com lease explícito + B10 | decidido ((2) ADR-5) |
| 6 | Auditoria = metadados por lease; gravação opt-in via `browse-capture`; nunca campo revelado | decidido ((2) ADR-6) |
| 7 | Política de canais: borda limitada; `watch` estado, `broadcast` pequeno, `mpsc` comandos; drop policy + contador obrigatórios | **proposto** ((4) §7) — aplicar via RA-STREAM-* |
| 8 | Payload: `Arc<Vec<u8>>` frame imutável; `Bytes` onde há fatiamento; `Value` só evento pequeno | **proposto** ((4) §7) |
| 9 | Fronteira CPU: `spawn_blocking` sempre; Rayon só bench ≥1,3× + pool dedicado | **proposto** ((4) §7) |
| 10 | Toolchain/lints: MSRV declarado, rustfmt único, lints por onda de crate | **parcial**: core decidido/aplicado (P0-R4); restante proposto |
| 11 | Memória como recurso: reservas RAII por Hunt/Raptor + caps por estrutura | **proposto** ((1) §2.5, (4) §7) |
| 12 | Ack do stream = auditoria/latência primeiro; crédito real só se caos exigir | **proposto** ((4) §7) — resolve divergência com (2), ver §1 |

## 7. Mapa rápido por fase (o que cada pesquisa muda)

| Fase | Já aplicado [C] | Pendente principal [P] |
|---|---|---|
| 1 Raptor/Flank | processo-por-Raptor, `launch_raptor` tipado, Flank TZ/locale/UA/viewport/geo, `rowser-raptor`/`rowser-pack`, hunt atrás de flag | hardening de canais CDP sob carga (RA-STREAM-*); soak 1 h manual |
| 2 Imprint | envelope cifrado, store atômico 0600, `PartialCapture` explícito | IDB real ou dump; caps validados com corpus |
| 3 Perception/`act` | `ax_snapshot`, `act` por `backendNodeId` atrás de flag | `MAX_AX_BYTES`; bench `ax_prune` antes de Rayon |
| 4 Flare/HumanControl | token/ator Flare; protótipo `rowser-stream` em branch separada com input completo e p95 evoluído (54–71 ms no E2E da evolução) | merge + relay/MCP atrás de flag; contadores de drop; `arkose`; WebRTC só com gatilho |
| 5 Vault | OpenBao KV2, capability/lease/replay, fill cego, TOTP | (fora do escopo desta consolidação) OTP IMAP/webhook antes do Flare |
| 6 Engine | gate fechado; desenho de medição P6-01 proposto | P6-01/P6-02 só com gatilho; P6-03 é decisão do operador |

## 8. Fontes por pesquisa (resumo; tabelas completas nas notas)

- (1) `rust-research-report.md` §5: Rust Style/API Guidelines, Clippy, Edition Guide
  2024, Tokio sync/`select!`/`JoinSet`, `CancellationToken`, Rayon, DataFusion
  `memory_pool`, Servo Book, CDP `browser_protocol.json`, BiDi W3C, Playwright
  contexts, chromiumoxide/fantoccini docs [E].
- (2) `stream-research.md` §8: ADDENDUM §7–7.2, `docs/rowser/*`, código
  `browse-cdp/browse-page/browse-capture/rowser-flare`, forwarder atual, medição
  local Chrome 159 loopback (60 fps/876 KB/s sintético, clip p50 46 ms) [E/C].
- (3) `rust-engines-research.md` §6: Servo/Ladybird/Blitz/Chromium Rust/Oxidation/
  chromiumoxide/chromey/thirtyfour/fantoccini/Obscura/Oxi/Wry/wasm-bindgen/CEF,
  acesso 2026-12-15 [E].
- (4) `rust-style-streaming-research.md` §8: Style/API Guidelines, Google Rust
  Style, Tokio streams, Biriukov backpressure, Rayon/crossbeam/flume/bytes docs.rs,
  Dantalion, tokio-tungstenite/hyper, Rust Blog 1.100.1/1.99.x [E].
- (5) `rust-perf-lowlevel-research.md` §9: Rust Performance Book, Nomicon, UCG,
  `std::simd` (nightly/#86656), Docker seccomp, cgroup-v2, crates.io/docs.rs pinados
  2026-12-15, código `browser.rs`/`protocol.rs`/`rowse.rs` @ `6610597` [E/C].
- (6) `rust-llm-agents-research.md` §7: `rmcp` 3.14.0, `rust-mcp-sdk` 2.1.1, MCP
  2026-07-28, Rig/Swarms RS, `rstructor`/`schemars`, HF `tokenizers`/`tiktoken-rs`,
  Candle/mistral.rs, LangDB→vLLora (ELv2) + código MCP/surface/rowse @ `6610597` [E/C].

Verificação local desta consolidação [C]: `git log`/`ls`/`grep` em
`/tmp/opencode/research-docs` @ `0e3ce14` (linhas e ausências citadas em §4/§5);
pesquisas 5–6 consolidadas na lane `research2-docs` @ `6610597` sem rodar código.
Limitação: nenhum binário, bench ou teste foi rodado nestas lanes de documentação.
