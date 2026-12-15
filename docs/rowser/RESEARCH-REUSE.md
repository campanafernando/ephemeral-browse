# Rowser — Reaproveitamento das pesquisas nas próximas fases (adendo)

> Adendo de reuso, **sem decisão nova**. Consolida onde cada pesquisa já feita
> (1–6) deve ser reaproveitada nas Fases 1-residual, 2, 3+ e produto, sem refazer
> medição nem reabrir ADR. Estado medido de código: integração @ `9bef366`
> (código `eee9661`), docs @ `f70491e`; gates Fase 1: soak 1 h medido, test8
> **1094 passed / 0 failed / 2 ignored**, fmt/clippy 0 (§12 ROADMAP).
> Próxima sessão: `/var/tmp/fefo/ephemeral/rowser-20261215/PHASE-1-HANDOFF.md`
> (Fase 0 gaps primeiro → foco Fase 1 → responsabilidade Fase 2). Playbook
> detalhado da Fase 2: `PHASE-2-HANDOFF.md` (mesmo dir. do handoff).
> PT-BR; ids/paths EN; sem segredo/PII. Backlog executável:
> [`RESEARCH-ACTIONS.md`](RESEARCH-ACTIONS.md); síntese/ADRs 1–12:
> [`RESEARCH-SYNTHESIS.md`](RESEARCH-SYNTHESIS.md).

## Como usar este adendo

1. Antes de abrir lane nova, procurar a pesquisa da tabela §7: se já decidido/medido, a lane **reusa** (cita doc/ID/teste), não re-pesquisa.
2. Item com gatilho só abre com a medição do gatilho anexada; reprovação vira “não fazer” documentado (sucesso de lane, `RESEARCH-ACTIONS.md` §8).
3. Nenhum reuso fura: 35 tools default/flag OFF, protocolo v3, gates F/G1/G2, token/valores nunca em output/log/audit, **P6-03**.
4. Ordem de consumo: Fase 1 residual (aceites §12) → Fase 2 (imprint/store/clone/stream) → Fase 3+ (AX/token/perf) → produto (stream/HumanControl); engines só com gatilho.

## 1. stream-research — WS binário, HumanControl, input/coords

**Artefatos:** [`STREAM-RESEARCH.md`](STREAM-RESEARCH.md) (transporte, medições,
ADRs), [`HUMAN-CONTROL.md`](HUMAN-CONTROL.md) (produto/UX), crate
`rowser-stream` + tool `human_control`, relatórios `reports/` da lane da pesquisa.

**Decisões travadas — não refazer:**
- Transporte v1 = **WS binário JPEG + `seq` + ack/credit + crop no servidor**; WebRTC só com gatilho (ADR-2): p95 rede real >250 ms com WS, banda móvel estourada com corpus real, ou requisito de vídeo contínuo.
- Ação humana é **ator nativo do motor** (`HumanControl`/`SessionLease`, take over/release, mesmo pipeline render/input/Flank/pausa); transporte é detalhe, nunca “stream de vídeo” na API/UX (ADR-1/addendum §7.2).
- Estados `running→challenge_detected→paused→human_active→verifying→resumed`, ou `failed/expired` com fallback; irmãos do Hunt nunca pausam (ADR-4).
- Token `rstr1` single-use HMAC/TTL/bind `(raptor,tab,origin,challenge)`, replay/revogação/rate-limit; **token nunca em output/audit/erro/chat/log**
  — entrega out-of-band (`take_pending_token`/webhook/painel) (ADR-3).
- Input completo já desenhado/protótipo: pointer/drag interpolado, wheel,
  teclado/texto, IME, touch/pinch, foco. Única verdade de coords:
  cliente manda fração do crop → servidor resolve crop→CSS→DPR (DPR só metadata).
  p95 input assertado ≤250 ms (medido 54–71 ms no protótipo evoluído).
- Auditoria só metadados; gravação opt-in via `browse-capture`; nunca campo revelado (ADR-6).
- Crop = fronteira de privacidade/fluidez (~46 ms/clip, poll, não vídeo contínuo);
  `full` só com lease explícito + guarda B10 (ADR-5).

**Reuso:**
- **Fase 1 residual:** fechar gate `protocol_send` no dispatch do relay e guarda
  B10 (senha revelada) no stream a partir do desenho da pesquisa — sem trocar
  transporte. Medir p95 real só se o aceite formal exigir rede não-loopback.
- **Fase 2:** perguntar “clone/imprint muda a sessão?” — clone é estado
  (cookies/storage), não stream; **medir** se a sessão clonada sustenta
  HumanControl sem reacender lease. Não acoplar clone ao WS.
- **Fase 3+/produto (Fase 4/produto §14 ROADMAP):** SDK/UI/mobile/a11y, eventos/
  webhook, detecção de challenges (arkose/FunCaptcha), estados visíveis,
  desconexão→`human_disconnected`/resume — tudo já especificado em
  `HUMAN-CONTROL.md` §9–§13/STREAM-RESEARCH §5–§6; implementar, não re-pesquisar.
- **Não fazer:** iniciar WebRTC/QUIC/tiles-CODEC sem gatilho ADR-2; expor token;
  prometer 60 fps em crop poll; tratar `captcha-drag` (ponte) como engine.

## 2. rust-research-report — style/API, lints, paralelismo, P0-R4

**Artefatos:** relatório `rust-research-report.md` (origem de
`RUST-STYLE-STREAMING.md` §2 e `RESEARCH-SYNTHESIS.md` §1–§2); entrega P0-R4
core (`8d88f86`): edition 2024/resolver 3, pin 1.99.1, `rustfmt.toml`
160/Max, `[workspace.lints]` core nos 14 crates.

**Reuso como guardrail de toda lane (F/G1/G2):**
- Style mecânico: fmt único, clippy deny core, `thiserror` em lib/`anyhow` na
  borda, `#[expect(reason)]` em vez de `#[allow]` novo, sem `Mutex` sobre `.await`,
  canais limitados, CPU-bound em `spawn_blocking`, erro tipado em vez de panic.
- Gates F (`cargo fmt --all -- --check`), G1 (clippy `-D warnings`), G2
  (workspace `--test-threads=1`, Chrome real, sem skip novo) valem para
  **todo crate novo** `rowser-*` e para qualquer lane de Fase 1/2/3+.
- Paralelismo (atores/`JoinSet`/semáforos RAII/cancel em árvore) já aplicado em
  `rowser-raptor`/`rowser-pack`: reusar o padrão, não redesenhar scheduler.

**Pendências (backlog `RA-STYLE-01..08` em [`RESEARCH-ACTIONS.md`](RESEARCH-ACTIONS.md) §2):**
MSRV/`rust-version` declarada (01), `rustfmt` 160×100 só com medição (02),
`pedantic` por onda de crate (03), `missing_docs`+`# Errors`/`# Panics` (04),
`unreachable_pub` por onda (05), `allow_attributes` deny/`expect` policy (06),
`#[non_exhaustive]` em erros públicos (07), auditoria `unwrap`/`expect` (08).
Cada uma fecha por onda/crate com gate da lane; nenhuma bloqueia Fase 2 se a
lane nova nascer já limpa nos lints core.

**Não fazer:** habilitar bloco de lints no workspace inteiro de uma vez (churn
medido ~4186 linhas no P0-R4); `allow` novo sem justificativa; trocar pin de
toolchain sem medir MSRV.

## 3. rust-engines-research — Chromium/CDP, alternativas, gate Fase 6

**Artefatos:** [`RUST-ENGINES.md`](RUST-ENGINES.md) (scorecard, cruzamento
0–6 §3, critérios de promoção §4, spikes S1–S6 §5); baseline
[`P6-01-HEADLESS-TELLS.md`](P6-01-HEADLESS-TELLS.md); gates P6-01/02/03 no
[`ROADMAP.md`](ROADMAP.md) §9.

**Decisões travadas — não trocar engine agora:**
- Produção-alvo fases 0–5 = **Chromium headless pinado + processo-por-Raptor +
  `browse-cdp` próprio + extensão v3/35 tools** (flag OFF intacta).
- `chromiumoxide`/`chromey`: só **referência/fallback** atrás de trait `Engine`
  (features mínimas); spike S6 mede tipos/backpressure, não substitui driver.
- `thirtyfour`/`fantoccini`: só **harness de conformidade** WebDriver/BiDi
  contra `browse-bidi`/`browse-conformance`, nunca driver principal.
- Wry/wasm-bindgen/Blitz: só superfícies futuras (UI do painel, preview no-JS,
  lógica Wasm no cliente de stream) — nunca engine de Raptor/agente.
- **CEF entra como 1º comparador em P6-02** (ao lado de `//content`), nunca
  produto antes do gate. Servo/Ladybird/Obscura/Oxi = watch/spikes S1–S5.
- P6-01 baseline feito (1 host, tells medidos); corpus formal ≥200 sessões só
  com gatilho. **P6-03 = go/no-go do operador — Fase 6 não inicia sem ele.**

**Reuso:**
- **Fases 1–2 como guardrail:** qualquer proposta de “trocar driver/lib de
  automação” passa pelo crivo de `RUST-ENGINES.md` §3–§4 (o que a fase exige ×
  o que a alternativa prova). Kill/egress/407/AX já provados no Chromium pinado
  são o baseline; alternativa sem paridade não reabre a decisão.
- **P6-01 tells como baseline reutilizável:** o corpus/método do baseline
  (`headless_tells`) é a semente do corpus formal; flake/tell novo entra como
  medição comparada ao baseline, não como opinião nova.
- **Critérios de promoção de backend (todos, mesmo corpus pinado):** paridade
  de ação ≥95% (meta P3-10); egresso distinto + 407 provados; AX sem expor
  `value`; HumanControl sem regressão de latência; **e** RSS −50% a paridade
  igual **ou** >100 Raptors/host no orçamento. Sem isso, spike não vira dep.
- **Não fazer:** reescrever Raptor/CDP/extensão por entusiasmo; spike com
  segredo/browser vivo/relay; prometer engine Rust como substituta hoje.

## 4. rust-style-streaming-research — canais, blocking, zero-copy

**Artefatos:** [`RUST-STYLE-STREAMING.md`](RUST-STYLE-STREAMING.md) §2–§5;
aplicação RA-STREAM em [`RESEARCH-ACTIONS.md`](RESEARCH-ACTIONS.md) §1/§3.

**Já aplicado (reusar, não re-implementar):** writer WS bounded 64 + timeout
tipado, `max_message_size` 128 MiB, screencast latest-only (fila 2 + ack single
task), base64 >128 KiB em `spawn_blocking`, broadcast 512/256, `StreamStats`
(RA-STREAM-01..04/06, `f4312f1`); RA-STREAM-05 **parcial** (network 512+reserva
64, console 256+reserva 1, drop counters; `browse-bidi/src/capture.rs` ainda
unbounded); RA-STREAM-07 aplicado (`StreamMetrics`, ack ADR-12 consultivo).

**Reuso nas próximas fases:**
- **Fase 2 (store/crypto/soak/clone):** canais limitados com cap justificado
  + drop/`Lagged` contado em toda borda nova (clone pump, store GC/eventos,
  métricas de soak); `spawn_blocking` para crypto/base64/JPEG > threshold;
  `watch`=estado latest-only, `mpsc`=comando, `broadcast` pequeno.
- **Fase 2 métricas/soak:** contadores metadata-only (`frames/dropped/coalesced/
  status_dropped` + análogos de imprint) como contrato de observabilidade —
  medir RSS/fds com os contadores ligados, como no soak 1 h da Fase 1.
- **Fase 3+ (AX):** pool RAII/`MAX_*` (§5 da nota) entra junto dos caps AX
  (PF-P1-08 ≡ RA-PERF-05); bench `ax_prune` antes de qualquer Rayon.
- Restante nomeado: fechar RA-STREAM-05 (`browse-bidi/src/capture.rs` bounded ou
  razão documentada) e reexecutar soak RSS 2 min sem consumidor de RA-STREAM-02
  só se o aceite formal exigir — não repetir o soak 1 h já medido.

**Não fazer:** `unbounded_channel` de evento de browser; `tokio::spawn` por
frame; lock sobre `.await`; adicionar **Rayon/crossbeam/flume** sem bench
(criterion ≥1,3× mediana, pool dedicado, sem p95 pior em `jpeg_crop_encode`/
`ax_prune`/`imprint_encrypt`/`base64_decode`); `Bytes` amplo sem cópia eliminada
provada (RA-PERF-01/02/03).

## 5. rust-perf-lowlevel-research — baseline, cópias, caps

**Artefatos:** [`RUST-PERF-LOWLEVEL.md`](RUST-PERF-LOWLEVEL.md) §6–§7;
backlog `PF-P0/P1/P2` em [`RESEARCH-ACTIONS.md`](RESEARCH-ACTIONS.md) §6.
**Nada de PF aplicado** — tudo é ordem de medição, não ganho prometido.

**Fatos:** gargalo é Chrome/compositor (`captureScreenshot` p50 ~46 ms, input p50 16,6 ms [E]; p95 HumanControl 54–71 ms [C]), não Rust/JSON. Release já LTO+codegen 1+panic abort+strip; workspace em `opt-level="z"`. Cópias do frame são o alvo barato, só após baseline.

**Reuso:**
- **Fase 2 — PF-P0 primeiro:** baseline criterion dos 5 hotspots + histograma p99 (PF-P0-01 ≡ RA-PERF-01) e dhat frame/drag/AX (PF-P0-02) precedem qualquer corte; são a régua do soak de 100 clones (P2-09) e dos budgets de imprint (mesmo harness da Fase 1: RSS slope, fds, p95/p99).
- **Fase 2 — PF-P1 com go/no-go por item:** cortes de cópia (PF-P1-01 parse
  `&text`/mover `params`; PF-P1-02 `Arc<Value>` fan-out; PF-P1-03 `encode_frame`
  `BytesMut`; PF-P1-04 base64 HITL fora da worker), `opt-level=3` por pacote
  quente (PF-P1-05, ≥1,1×), alocador global mimalloc→jemalloc (PF-P1-06,
  p99 −10% **ou** RSS −10%), layout AX tipado/`FrameHeader.kind` sem `String`
  (PF-P1-07), `MAX_AX_BYTES`/`MAX_AX_NODES` + reserva RAII (PF-P1-08).
  Imprint entra nos mesmos benches (`imprint_encrypt`, clone soak).
- **Fase 3:** budgets de AX (§12 Fase 3: p95 <500 ms/5k nós, caps por aba/
  snapshot) medidos com PF-P0-01/PF-P1-08; cap sem corpus P3 vira chute — calibrar.
- **Fase 4/stream:** PF-P1-03/04 e PF-P0-02 (dhat do frame) antes de tocar o
  caminho de frame; `Arc<Vec<u8>>` segue correto para JPEG imutável.
- **PF-P2 só com perfil/gatilho:** `SmallVec`/FxHash interno, `sha2` SHA-NI no
  lugar do hand-rolled, `zerocopy` (só se header >5% do frame), `rkyv`/`bumpalo`
  para artefatos transitórios/grandes, `rtrb`/memfd shm só com processo
  separado + gate de segurança, spike io_uring isolado `/tmp` (seccomp bloqueia
  por default no container [E]).

**Não fazer:** `unsafe` novo fora de `rowser-ffi` (Fase 6); alocador/SIMD/
io_uring/arena/shm sem medir; esperar queda do RSS do Chrome via alocador do
relay (RSS do Chromium é processo separado); `Bytes` por inércia.

## 6. rust-llm-agents-research — MCP próprio, outputSchema, tokens

**Artefatos:** [`RUST-LLM-AGENTS.md`](RUST-LLM-AGENTS.md) §3–§5; backlog
`LA-P0/P1/P2` + spikes S1–S7 em [`RESEARCH-ACTIONS.md`](RESEARCH-ACTIONS.md) §7.

**Decisões travadas:**
- **Manter o server MCP próprio** stdio 2 eras (`2025-11-25`…`2024-11-05` +
  `2026-07-28` discover/_meta) + skills SEP-2640 + instalador
  opencode/Claude/Codex/etc. (LA-P0-05). Rowser é ferramenta MCP; Rig/Swarms/`llm`
  não substituem opencode+FEFO (loop do agente fica fora).
- `rmcp` 3.14.0 (S1/LA-P1-01) e `rust-mcp-sdk` 2.1.1 (S2/LA-P1-02): só **spikes
  isolados**, escolher **0 ou 1** SDK HTTP, nunca os dois, só com paridade.
- Tokenizer real (LA-P1-03/S3) só com erro medido >15% (limiar da nota).
  `rstructor` só harness derive (LA-P1-04); gateway só multi-provider+redação
  com licença aprovada (LA-P1-05/S6 — atenção ELv2≠OSI do LangDB→vLLora).
- **Não fazer:** Candle/mistral.rs no browser/relay; cache semântico com dado de
  página; chave de provedor LLM em contexto/log/tool arg; furar P6-03/trocar
  default 35/flag OFF; construir sobre sampling/roots/logging deprecated (SEP-2577);
  SSE artesanal sem parser/backpressure.

**Já aplicado @ `eee9661` (reusar como contrato):**
- LA-P0-01: `outputSchema` em `ax_snapshot` (objeto só em `mode:"ax"`;
  `compact`/`aria` texto sem `structuredContent`), `vault_fill` (espelha
  `fill_secret`), `human_control` (frouxo, sem `required`, sem campo de token).
- LA-P0-02: auditado sem mudança — falhas de tool já são `isError:true`;
  só parse/método/URI viram erro de protocolo (`-32700`/`-32601`), com teste
  `mcp_protocol` cobrindo tool desconhecida × protocolo.
- LA-P0-04: contagens **medidas** via `tools/list` real stdio `--tools all` +
  extensão fake — OFF **35/36**, ON **46/47** (Labs `pdf` off/on; superfície
  `plain` do OpenCode tem menos, não medida).

**Reuso:**
- **Fase 2:** tools novas (`imprint_save`/`imprint_clone` e afins) nascem com
  `outputSchema` no padrão LA-P0-01 (erro de forma = `isError:true` genérico,
  nunca panic; schema loose “may carry more keys”) e entram na suíte de
  conformance `mcp_protocol`/`tools/list` real — contagem nova sempre medida,
  nunca derivada em doc.
- **Fase 2/3 token budget:** **LA-P0-03 medido (2026-12-15, `2a20502`):** corpus AX de 12
  páginas reais, mediana de redução **92,30%** em `o200k_base` (alvo **provisório** GPT-4o;
  DeepSeek 1214 sem tokenizer público, decisão final = operador/cliente); `chars/4` vs `o200k`
  no AX: erro mediano **42,88%** → **LA-P1-03 disparado** (>15%). Antes de prometer número de
  tokens de Hunt/AX snapshots, o alvo precisa ser decidido e (se aceito o gatilho) o tokenizer
  real adotado no budget de percepção. Hoje `maxTokens*4` segue heurística declarada.
- **Fase 3+/produto:** FEFO/opencode/Claude/Codex consomem o mesmo server
  próprio; qualquer spike S1/S2 roda no harness S7 (eras, skills, surfaces
  `plain`/`execute`/`all`) com tabela go/no-go — sem paridade, não promove.

## 7. Tabela-mestre: artefato/pesquisa → uso por fase

| Artefato / pesquisa (doc) | IDs | Fase 1 residual | Fase 2 | Fase 3+ / produto | Gatilho | Não fazer |
|---|---|---|---|---|---|---|
| stream-research — [`STREAM-RESEARCH.md`](STREAM-RESEARCH.md), [`HUMAN-CONTROL.md`](HUMAN-CONTROL.md), crate `rowser-stream` | ADR-1..6/12, H7-* (ROADMAP §14) | fechar `protocol_send`/B10 a partir do desenho; p95 só se aceite exigir rede real | medir sessão clonada sob HumanControl (não acoplar clone↔WS) | SDK/UI/mobile/a11y/webhook, detecção arkose/FunCaptcha, multi-operador | WebRTC: ADR-2 (p95>250 ms real, banda móvel, vídeo contínuo) | expor token; prometer crop=vídeo; WebRTC sem gatilho |
| rust-research-report (style) — síntese §1/§2 em [`RESEARCH-SYNTHESIS.md`](RESEARCH-SYNTHESIS.md) | P0-R4, RA-STYLE-01..08 | gates F/G1/G2 em toda lane de aceite formal | mesmo guardrail em crates `rowser-imprint`/store | ondas por crate (`pedantic`/`missing_docs`/`non_exhaustive`/`# Errors`) | MSRV medido (RA-STYLE-01) antes de trocar pin | lint em bloco workspace; `allow` novo sem reason |
| rust-engines-research — [`RUST-ENGINES.md`](RUST-ENGINES.md), [`P6-01-HEADLESS-TELLS.md`](P6-01-HEADLESS-TELLS.md) | RA-ENG-01..08, S1–S6, P6-01/02/03 | crivo §3–§4 p/ qualquer troca de driver; baseline tells como régua | guardrail “não trocar engine” em imprint/clone | P6-01 formal → P6-02 (CEF 1º) → P6-03 operador | gatilho 2: >30% bloqueadas **ou** >100 Raptors/host inatingível | furar P6-03; spike com segredo/relay vivo |
| rust-style-streaming-research — [`RUST-STYLE-STREAMING.md`](RUST-STYLE-STREAMING.md) | RA-STREAM-01..07, RA-PERF-01..06 | RA-STREAM-05 restante (`browse-bidi`) só se aceite exigir | canais limitados+contadores em store/clone/soak; `spawn_blocking` crypto/base64 | caps AX + pool RAII (RA-PERF-05/06) | Rayon ≥1,3×; `Bytes` com cópia eliminada; crossbeam/flume com caso MPMC | unbounded de evento; spawn por frame; lib sem bench |
| rust-perf-lowlevel-research — [`RUST-PERF-LOWLEVEL.md`](RUST-PERF-LOWLEVEL.md) | PF-P0-01/02, PF-P1-01..08, PF-P2-01..08 | régua p/ ressalvas formais (não repetir soak 1 h) | PF-P0 baselines antes do soak 100 clones; `imprint_encrypt` nos benches | budgets AX (p95<500 ms/5k), caps, layout tipado | alloc/SIMD/io_uring/rkyv/shm só com perfil (PF-P2) | `unsafe`/alocador/io_uring sem medir; esperar RSS Chrome cair |
| rust-llm-agents-research — [`RUST-LLM-AGENTS.md`](RUST-LLM-AGENTS.md) | LA-P0-01..05, LA-P1-01..06, LA-P2-01..04, S1–S7 | conformance `tools/list` real como evidência de superfície | `outputSchema` em `imprint_*`; testes `mcp_protocol` | LA-P0-03 **medido** (92,30% o200k; LA-P1-03 disparado) → tokenizer real só com alvo decidido | spikes S1/S2 (≤1 SDK) só com paridade S7 | rmcp+SDK juntos; Candle/mistral no browser; cache semântico c/ página |

## 8. Links

- Síntese/ADRs: [`RESEARCH-SYNTHESIS.md`](RESEARCH-SYNTHESIS.md) (§1A pesquisas 5–6).
- Backlog executável/IDs: [`RESEARCH-ACTIONS.md`](RESEARCH-ACTIONS.md) (RA-*/PF-*/LA-*).
- Fases/§12: [`ROADMAP.md`](ROADMAP.md); desenho: [`ARCHITECTURE.md`](ARCHITECTURE.md).
- Stream/HumanControl: [`STREAM-RESEARCH.md`](STREAM-RESEARCH.md) · [`HUMAN-CONTROL.md`](HUMAN-CONTROL.md).
- Engines/P6: [`RUST-ENGINES.md`](RUST-ENGINES.md) · [`P6-01-HEADLESS-TELLS.md`](P6-01-HEADLESS-TELLS.md).
- Próxima sessão (contrato): `/var/tmp/fefo/ephemeral/rowser-20261215/PHASE-1-HANDOFF.md`;
  playbook Fase 2: `/var/tmp/fefo/ephemeral/rowser-20261215/PHASE-2-HANDOFF.md`.
