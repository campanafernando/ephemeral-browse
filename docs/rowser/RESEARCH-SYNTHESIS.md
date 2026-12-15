# Rowser — Síntese cruzada das pesquisas Rust/engine/stream (decisões, ADRs, status real × proposta)

> Consolidação `research-docs` (2026-12-15). Fontes primárias:
> (1) `rust-research-report.md` — styleguides, paralelismo pesado, Rust no browser (fases 1–5);
> (2) `stream-research.md` — transporte de render/input e HumanControl nativo;
> (3) `rust-engines-research.md` — engines/FFI/automação/headless;
> (4) `rust-style-streaming-research.md` — style/API, streaming/backpressure, CPU-bound, memória/zero-copy.
> Notas consolidadas neste conjunto: `RUST-ENGINES.md`, `RUST-STYLE-STREAMING.md`;
> backlog executável: `RESEARCH-ACTIONS.md`. Base de código verificada:
> worktree `research-docs` @ `0e3ce14` (merge P0-R4 com lanes p5/hunt/act/imprint).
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
| `rowser-stream` bounded/latest-only (**branch separada**) | `FrameHub` `watch` latest-only, saída 32 `try_send`, pointer `mpsc(8)`+`MoveSlot`, ack 8; evolução stream-evolve: pump por deadline, crop real, grace de desconexão, multi-operador busy/resume, notifier webhook, CLI | branch `rowser-stream` @ `1abf27f` (+ evolução sem commit na lane); **não** está em `research-docs` @ `0e3ce14` — merge/integração pendentes |
| P0-R3 guard | `browse-script` recusa `eval`/`page.evaluate`/`locator.evaluate`/`query` em aba com registry de segredo, antes do attach, sem valor | `8c63bdb` |
| P1-09 hunt | tool MCP `hunt` atrás de flag sobre o scheduler do pack (validação antes de spawn, cleanup em timeout/partial/failfast) | `26b1b09`, merge `606c540`; `browse-relay/src/rowse.rs` §Hunt |
| P2 store (P2-06/P2-04) | store de imprint atômico 0600, ciphertext-only, sobrevive a restart com chave; IDB não capturado declarado `PartialCapture` explícito | `c7cd575`, merge `467b61a`; `rowse.rs` imprint store |
| P5 vault (P5-02/04/05) | cliente OpenBao KV v2 no crate, capability/lease/replay, adaptador de fill cego | `2b6cc8f`, merge `9584d49` |
| P1-11/processo-por-Raptor, Flank, `act` | extensão recusa browser-level (`Not allowed`) ⇒ processo-por-Raptor; `launch_raptor` tipado sem fallback; `act` por `backendNodeId` com recheck anti-TOCTOU atrás de flag | `a145376`, `38f9559`, `0704832`/`48805e8` |

## 5. Pendente — proposta ainda não aplicada (não contar como feito)

### P0 stream/backpressure hardening (caminho CDP) **[P com presença C]**

Verificado @ `0e3ce14` — todos ainda presentes (linhas atuais pós-fmt):

1. Writer WS do CDP `mpsc` **unbounded** — `browse-cdp/src/browser.rs:351`.
2. Screencast frames `mpsc` **unbounded** + `tokio::spawn` por frame para ack +
   `base64::decode` inline na worker — `browse-cdp/src/screencast.rs:23,41,93`.
3. `broadcast(8192)`/`(4096)` de `CdpEvent` com `Value` e `broadcast(2048)` de
   `PageEvent` — `browser.rs:352,737`, `lib.rs:665`; sem teto de bytes por subscriber.
4. `max_message_size(512 MiB)` permissivo — `browser.rs:345`.
5. Base64/JPEG de HITL na worker Tokio — `browse-page/src/hitl.rs:363`.
6. Eventos `network`/`console` unbounded — `network.rs:462`, `console.rs:76`;
   engine→host QuickJS unbounded — `host.rs:115` (manter só com cap de
   bytes/logs); saída WS do relay unbounded — `handshake.rs:340`, `link.rs:434`.
7. No protótipo `rowser-stream`: drop silencioso sem contador no `try_send` e
   `encode_frame` com cópia do JPEG (branch separada — corrigir antes/junto do merge).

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

Verificação local desta consolidação [C]: `git log`/`ls`/`grep` em
`/tmp/opencode/research-docs` @ `0e3ce14` (linhas e ausências citadas em §4/§5).
Limitação: nenhum binário, bench ou teste foi rodado nesta lane de documentação.
