# Rowser — Backlog acionável das pesquisas (engines + style/streaming + perf/low-level + LLM/agents)

> Traduz `RUST-ENGINES.md`, `RUST-STYLE-STREAMING.md`, `RUST-PERF-LOWLEVEL.md` e
> `RUST-LLM-AGENTS.md` (e, por elas, as pesquisas cruzadas em `RESEARCH-SYNTHESIS.md`)
> para tarefas executáveis por lane.
> **Sem prazos e sem números prometidos**: esforço é S/M/L relativo; todo ganho é
> hipótese até a medição da própria tarefa. Nenhuma tarefa aqui abre o gate P6-03,
> troca a engine, ou muda a superfície default (35 tools/v3, flag OFF).
>
> Colunas: **ID** · atividade/lane · escopo/arquivos prováveis · aceite verificável ·
> teste/medição · esforço · risco/gatilho · prioridade · dono/fase.
> “Dono/fase” = fase do ROADMAP onde a lane nasce; quem executa é definido pelo
> orquestrador da fase (contrato de lane separado). Linhas de código são as atuais
> @ `0e3ce14` (pós-P0-R4); re-localizar por símbolo antes de editar.
>
> Gates comuns (toda lane de código, cwd `rust/`):
> `cargo fmt --all -- --check` ·
> `cargo clippy --workspace --all-targets --locked -- -D warnings` ·
> `cargo test -p <crate> --locked -- --test-threads=1` (Chrome real quando o aceite
> exigir, via env do harness existente) · sem segredo/PII no diff.

> **Status aplicado medido @ `4269f50` (2026-12-15; supersede o retrato @ `3cc43c1` abaixo):**
> - **RA-STREAM-01/02/03/04/06 aplicados** em `f4312f1` (merge `6ffbb2e`): writer WS CDP
>   bounded (fila 64, timeout tipado), `max_message_size` 128 MiB (era 512 MiB),
>   screencast latest-only (fila bounded 2, ack em task única), base64 >128 KiB em
>   `spawn_blocking`, broadcast 512/256 com `Lagged` contado, `StreamStats`.
>   **Limite:** o soak RSS 2 min sem consumidor (aceite de RA-STREAM-02) **não foi reexecutado**
>   nesta lane (o soak de 300 s do P1-12 é harness do pack, não este aceite).
> - **RA-STREAM-05 PARCIAL** em `1f7f178` (merge `d591169`): `browse-cdp` network bounded
>   512 + reserva terminal 64, console bounded 256 + reserva 1, drop counters
>   (`network_dropped`/`network_terminal_dropped`/`console_dropped`) em `StreamStats`;
>   `browse-bidi/src/capture.rs` ainda `unbounded_channel` de produção — fora do escopo da lane.
> - **RA-STREAM-07 APLICADO** em `1f7f178`: `StreamMetrics`
>   (`frames_sent`/`dropped_frames`/`coalesced_frames`/`status_dropped`) agregado no
>   `StreamServer`, status JSON aditivo com os contadores e ack documentado (ADR-12:
>   auditoria/latência + janela soft de 8, não crédito de flow-control). Drop nunca silencioso.
> - **Soak:** 300 s medido no P1-12 (39.538 hunts/316.304 tasks, RSS slope 0,63 kB/s flat
>   fds/threads, 0 zumbis/permits); **soak 1 h `SOAK_FULL=1` medido/fechado @ `9bef366`**
>   (485524 hunts/3884192 tasks, RSS 5500→5108 kB slope -0,1 kB/s, 7 passed EXIT:0;
>   fecha RA-P2-04 no recorte P1-12).
> - **RA-STYLE (P0-R4 core) aplicado** em `8d88f86` (merge `0e3ce14`): edition 2024,
>   toolchain/rustfmt, lints core. **Pendentes** RA-STYLE-01..08: MSRV/`rust-version`,
>   `pedantic`, `missing_docs`, `unreachable_pub`, `allow_attributes`, `#[non_exhaustive]`,
>   `# Errors`, auditoria `unwrap`/`expect` (nenhum marcado aplicado sem medição nova).
> - **RA-ENG-07 (P6-01 baseline) aplicado** em `e87932d`: tells medidos em 1 host Chrome 159
>   ([`P6-01-HEADLESS-TELLS.md`](P6-01-HEADLESS-TELLS.md)); corpus formal ≥200 sessões
>   **pendente**; mitigação não aplicada. RA-ENG-01..06/08, RA-PERF-* e RA-P2-* seguem
>   **pendentes/gatilhos** (§3–§5). **P6-03 intocado** — nada aqui abre o gate da fase 6.
> - **Pesquisas 5–6 consolidadas @ `6610597` (2026-12-15, lane `research2-docs`):**
>   [`RUST-PERF-LOWLEVEL.md`](RUST-PERF-LOWLEVEL.md) (IDs `PF-*`, §6) e
>   [`RUST-LLM-AGENTS.md`](RUST-LLM-AGENTS.md) (IDs `LA-*`, spikes S1–S7, §7).
>   **Atualização @ `eee9661` (2026-12-15, lane `la-p0` `c00ac0f`):** LA-P0-01 **aplicado**,
>   LA-P0-02 **auditado sem mudança** (tool errors já `isError:true`; teste MCP tool
>   desconhecida vs protocol errors), LA-P0-04 **medido** (`tools/list` real via MCP stdio
>   `--tools all` + extensão fake: OFF 35/36, ON 46/47 — bate com docs), LA-P0-05 **mantido**
>   (server próprio). **PF-* nada aplicado**; LA-P0-03 (tokenizer real/modelo-alvo+bench)
>   segue pendente — `maxTokens*4` continua. RA-STREAM-05 segue **parcial** e RA-STREAM-07
>   **aplicado** (conferido nos docs atuais @ `4269f50`/`6610597`; manter — não promover o 05 a
>   aplicado sem fechar `browse-bidi/src/capture.rs`).
> - **Fase 3 mediu LA-P0-03 (2026-12-15, lane `p3-corpus` @ `2a20502`):** corpus de 12 páginas HTML
>   públicas reais (offline, hashes no manifest), 4 contadores. **Modelo-alvo provisório: GPT-4o
>   `o200k_base`** (DeepSeek V4.1 Flash 1214 não expõe tokenizer público; decisão final do
>   operador/cliente). Redução AX vs HTML: mediana **92,30%** (`o200k`; chars4 95,17%, cl100k
>   92,25%, hf_gpt2 94,71%). `chars/4` vs `o200k` no AX: erro mediano **42,88%** (p95 46,01%) →
>   **gatilho LA-P1-03 DISPARADO** (>15%). Budget de produção **não** mudou: `maxTokens*4`
>   continua heurística declarada. Doc: [`PERCEPTION-TOKENS.md`](PERCEPTION-TOKENS.md).
> - **PF-P0-01 baseline medido / PF-P0-02 bloqueado (`4556f9c`):** 5 hotspots com p50/p95/p99
>   em release e N registrado ([`PF-P0-BASELINE.md`](PF-P0-BASELINE.md)); `dhat` não está no
>   cache offline e não há valgrind/heaptrack/perf no container → só proxy rotulado, **nunca**
>   chamado de dhat. Nada de PF-P1 aplicado.
> - **Caps AX wired (`a269f65`):** `MAX_AX_NODES=20_000`/`MAX_AX_BYTES=2_000_000` com
>   `ResourceExhausted` antes de serializar (testes fake 20.001 nós / role 2 MB), fechando o
>   aceite de `RA-PERF-05`/`PF-P1-08` (sem reserva RAII nova).

## 1. P0 — stream/backpressure hardening (caminho CDP)

| ID | Atividade/lane | Escopo/arquivos | Aceite verificável | Teste/medição | E | Risco/gatilho | Pri | Dono/fase |
|---|---|---|---|---|---|---|---|---|
| RA-STREAM-01 | Writer WS do CDP bounded | `browse-cdp/src/browser.rs` (`WsConnection`, fila `out` @ ~351) | nenhuma fila de socket unbounded de produção; comando usa `send().await` com timeout; ack/telemetria usa `try_send` com contador | teste com socket lento (writer bloqueado): RSS/fila não crescem; comando estoura erro tipado por timeout, sem panic | S | mudar semântica de entrega de comando — mitigar com teste de comando normal + lento | P0 | F1 (`browse-cdp`) |
| RA-STREAM-02 | Screencast latest-only + ack sem spawn por frame | `browse-cdp/src/screencast.rs` (@ ~23,41); consumidor em `browse-cdp`/`rowse-stream` (branch separada) | frames bounded ou `watch` latest-only; zero `tokio::spawn` por frame; reader CDP nunca bloqueado por consumidor parado | 2 min de animação sem consumidor: RSS flat (±5%), `dropped>0` observável, ack continua sem task explosão | M | perda de frame em consumidor lento é aceitável por desenho — registrar política | P0 | F1/F4 |
| RA-STREAM-03 | Base64/JPEG screencast+HITL em `spawn_blocking` | `browse-cdp/src/screencast.rs` decode @ ~93; `browse-page/src/hitl.rs` encode @ ~363 | CPU de frame > ~64 KiB fora da worker Tokio; caminho pequeno pode ficar inline com justificativa no código | p95 de comando CDP sem regressão vs baseline da lane; bench `base64_decode` antes/depois registrado | S | overhead de handoff em frame pequeno — threshold documentado | P0 | F1/F4 |
| RA-STREAM-04 | Reduzir `broadcast` e `max_message_size`; contar `Lagged` | `browse-cdp/src/browser.rs:345,352,737`; `lib.rs:665` (`broadcast(2048)`) | capacidades novas justificadas por cálculo de pior caso por tipo de evento no PR; `Lagged` contado/logado, nunca ignorado em silêncio | cálculo anexado (bytes/evento × capacidade × subscribers); teste com subscriber lento e evento grande: memória teto respeitado | M | reduzir demais derruba evento legítimo — separar controle × frame/volume (§3.4 de RUST-STYLE-STREAMING) | P0 | F1 |
| RA-STREAM-05 | Auditar unbounded restantes (**PARCIAL @ `1f7f178`: `browse-cdp` network/console bounded; `browse-bidi/src/capture.rs` ainda unbounded, fora do escopo**) | `browse-cdp/src/network.rs:462`, `console.rs:76`; `browse-script/src/host.rs:115`; `browse-relay/src/handshake.rs:340`, `link.rs:434`; `browse-bidi/src/transport.rs`, `capture.rs` (só se produção) | cada canal de produção: bound+política OU razão anti-deadlock documentada com cap de bytes/logs (caso QuickJS host) | grep final sem `unbounded_channel` de produção injustificado; teste: página ruidosa/consumidor lento sem crescimento | M | cap no host QuickJS pode deadlockar thread JS — cap é de conteúdo, reply síncrona preservada | P0 | F1/F3/F5 |
| RA-STREAM-06 | Caps + métricas de canal | constantes de canal em `browse-cdp`, `browse-relay`, `rowse-stream` (quando mergear) | toda constante de capacidade com comentário de justificativa + `dropped`/`Lagged`/`coalesced` expostos em status/log metadata-only | teste de backpressure do stream: cliente que não acka ⇒ `dropped>0`, input nunca bloqueado por frame (critério já desenhado em stream-research §6) | S | métrica com texto de página/segredo — só contadores e ids | P0 | F1/F4 |
| RA-STREAM-07 | Drop silencioso no stream (**APLICADO @ `1f7f178`**) | `rowser-stream/src/server.rs` (`StreamMetrics`: `frames_sent`/`dropped_frames`/`coalesced_frames`/`status_dropped`), `protocol.rs` `contract_json` | `dropped` contado no evento de status (campos aditivos); semântica do ack documentada (auditoria × crédito, ADR-12) | unit (`enqueue_frame_counts_sent_and_dropped`, `status_text_carries_frame_counters`) + integração `stream_drop_metrics` (3 runs verdes) | S | feito; janela ack 8 < fila 32 separa `coalesced_frames` de `dropped_frames` por desenho | P0 | F4 |

Dependência (fora deste backlog, lane própria): merge/integração do `rowser-stream`
ao relay/MCP atrás de flag — **feita** @ `659309c`/`3cc43c1`. RA-STREAM-06 aterrissou no
caminho CDP (`f4312f1`); RA-STREAM-07 **aplicado** no crate (`1f7f178`, `StreamMetrics`);
RA-STREAM-05 **parcial** (`browse-cdp` bounded; `browse-bidi/src/capture.rs` unbounded segue fora).

## 2. P0 — style/lint/MSRV (P0-R4 core já feito)

Feito e **não** re-trabalhar: edition 2024, `rust-toolchain.toml` (pin 1.99.1),
`rustfmt.toml` (160/Max por churn medido), lints core em deny, fmt global — commit
`8d88f86`, merge `0e3ce14`. As tarefas abaixo são só o restante medido como diferido.

| ID | Atividade/lane | Escopo/arquivos | Aceite verificável | Teste/medição | E | Risco/gatilho | Pri | Dono/fase |
|---|---|---|---|---|---|---|---|---|
| RA-STYLE-01 | Declarar MSRV (`rust-version`) | `rust/Cargo.toml` `[workspace.package]`; CI/lane de release | MSRV = menor versão que compila+testa o workspace, medida (não “latest”); toolchain pin revisitado contra o MSRV com decisão registrada | `cargo msrv` (ou matriz manual); `cargo +<MSRV> test` verde registrado; divergência pin×MSRV (§1 de RESEARCH-SYNTHESIS) resolvida em texto | S | dep atual exigir MSRV maior que o desejado — medir antes de fixar número | P0 | transversal F1 |
| RA-STYLE-02 | Revisitar `rustfmt` 160 × 100 (só com medição) | `rust/rustfmt.toml` | manter 160/Max OU migrar para 100 com churn medido e aceite explícito; nunca config por crate | contagem de hunks de diff nas duas configs anexada (método do P0-R4) | S | churn de merge em lanes ativas — janela sem lane de código quente | P0* | transversal (*só se RA-STYLE-01 reabrir toolchain) |
| RA-STYLE-03 | `pedantic` por onda de crate | `[workspace.lints.clippy]` + crates `rowser-*` primeiro | `pedantic = warn` ativo nos crates-alvo com zero warnings novos sob `-D warnings` do gate da lane | `cargo clippy -p <crate> --all-targets --locked -- -D warnings` | M | centenas de warnings (medido no P0-R4) — onda por crate, nunca workspace inteiro de uma vez | P0 | transversal |
| RA-STYLE-04 | `missing_docs` + `# Errors`/`# Panics` | crates `rowser-*`; depois `browse-*` públicos | `#![warn(missing_docs)]` nos crates-alvo; toda `fn` pública com `Result` tem `# Errors`; onde há `expect`, `# Panics` | `cargo doc --workspace --no-deps` sem warnings novos; grep `# Errors` > 0 nos alvos | M | doc virar ruído — só API pública, exemplo mínimo onde couber | P0 | transversal |
| RA-STYLE-05 | `unreachable_pub` por onda | bin `rowser` + test-support primeiro (maior ruído medido) | lint warn ativo nos alvos com `pub` removido/`pub(crate)` correto; API pública compila igual | `cargo clippy -p <alvo> --all-targets -- -D warnings`; testes do crate verdes | M | quebrar re-export usado por outra crate — conferir com `cargo check --workspace` | P0 | transversal |
| RA-STYLE-06 | `allow_attributes` deny + `expect` policy | workspace; restantes: 3× `#[allow]` em `browse-page/src/secret.rs` + 1× `unused_imports` | só fecha quando `secret.rs` da lane dona estiver mergeada e o caso `unused_imports` resolvido (cfg-gated re-export ou equivalente); daí em diante `#[allow]` novo = review fail | grep `#[allow` = 0 em produção (testes com justificativa); `expect` sem `reason` = 0 | S | `expect` não atravessa lib+test — não forçar site impossível; documentar exceção | P0 | transversal (dep. lane secret) |
| RA-STYLE-07 | `#[non_exhaustive]` em enums públicos de erro | `rowser-raptor`, `rowser-pack`, `rowser-vault`, `rowser-flare` e afins | todo enum de erro público-alvo com `#[non_exhaustive]`; match de consumidor externo continua compilando via wildcard | `cargo check --workspace`; `cargo semver-checks` se adotado na lane | S | match exaustivo interno quebra — ajustar call sites na mesma lane | P0 | transversal |
| RA-STYLE-08 | Auditoria `unwrap`/`expect` de produção | todos os crates; começar por request paths (`browse-relay`, `browse-cdp`, `rowse-stream`) | lista por crate: produção × init/teste; `unwrap`/`expect` de produção restantes com `reason` e `# Panics`, ou erro tipado | grep auditado anexado; nenhum `panic!` de entrada de usuário (teste com entrada inválida) | M | `panic=abort`: expect frouxo aborta — priorizar paths de input/rede | P0 | transversal/F1 |

## 3. P1 — medição primeiro: Bytes, Rayon, memória

| ID | Atividade/lane | Escopo/arquivos | Aceite verificável | Teste/medição | E | Risco/gatilho | Pri | Dono/fase |
|---|---|---|---|---|---|---|---|---|
| RA-PERF-01 | Benches criterion base (sem lib nova) | `rust/crates/*/benches/` (novo, aditivo) | benches `base64_decode`, `jpeg_crop_encode`, `ax_prune`, `imprint_encrypt`, `frame_encode` rodam com harness existente; baseline registrada | `cargo bench -p <crate> --bench <nome> --locked` verde; números anexados à lane | M | bench virar cerimônia — só os 5 hotspots nomeados | P1 | F1/F3/F4 |
| RA-PERF-02 | `bytes::Bytes`/`BytesMut` no frame path (só se RA-PERF-01 aprovar) | `rowse-stream/protocol.rs` (encode_frame), depois `CdpEvent` se provado | ≥1 cópia por frame eliminada; zero regressão de latência p95; `Arc<Vec<u8>>` mantido onde payload é imutável sem fatiamento | bench `frame_encode` antes/depois na mesma máquina; teste de frame do stream verde | M | `Bytes` por inércia sem fatiamento — gate é a cópia eliminada, não a troca | P1 | F4 |
| RA-PERF-03 | Pool Rayon dedicado (só com bench ≥1,3×) | novo pool em crate de percepção/stream; `spawn_blocking` como fronteira | ganho >1,3× mediana sem p95 pior em RA-PERF-01; pool dedicado (núcleos físicos), `max_cpu_jobs` no `PackLimits`, sem `par_iter` na worker | bench antes/depois; teste de cancelamento/timeout do job CPU | M | saturar blocking pool / competir com I/O — pool separado é requisito, não opcional | P1 | F3/F4 |
| RA-PERF-04 | `crossbeam`/`flume` | — (só com caso concreto) | ADR curto com caso MPMC ou ponte blocking↔async real; sem caso, tarefa fecha como “não fazer” | revisão do ADR na lane | S | lib por entusiasmo — gatilho em RESEARCH-SYNTHESIS §3 | P1 | transversal |
| RA-PERF-05 | Caps AX (`MAX_AX_BYTES`/`MAX_AX_NODES`) — **APLICADO @ `a269f65`** | `browse-relay/src/rowse.rs` (`MAX_AX_NODES:645`, `MAX_AX_BYTES:649`, `collect_ax:836`) | estouro vira erro tipado `ResourceExhausted` (não OOM nem truncamento silencioso de nó acionável); cap por snapshot (não há cache AX persistente por aba; só refs) | testes fake 20.001 nós / role 2 MB; fixture 5k normal sem regressão ([`PERCEPTION.md`](PERCEPTION.md) §3.5) | S | cap baixo demais corta página legítima — calibrado com corpus P3 | P1 | F3 |
| RA-PERF-06 | Pool de memória RAII por Hunt/Raptor | `rowser-pack` (`PackLimits`), reservas em imprint/AX/buffers | reserva libera no drop (teste); estouro = `ResourceExhausted` tipado; RSS do Chromium continua fora do pool (processo separado, contado como reserva fixa se medido) | teste de estouro + soak curto flat; fds/tasks baseline | L | pool virar contabilidade fake — só reservar o que a lane aloca de fato | P1 | F1 |

## 4. P1 — engines: spikes S1–S6, P6-01 e caminho para P6-02

Pré-condição de todas: binário só em worktree/`/tmp` descartável, sem segredos, sem
browser vivo/relay, corpus versionado (fixtures locais + páginas públicas sem
login). Cada spike entrega tabela curta + decisão go/no-go — nunca dependência
direta no workspace. Critério de promoção de qualquer backend: ver
`RUST-ENGINES.md` §4 (paridade ≥95%, egresso+407, AX sem `value`, sem regressão
HumanControl, **e** RSS −50% **ou** >100 Raptors/host).

| ID | Atividade/lane | Escopo | Aceite verificável | Teste/medição | E | Risco/gatilho | Pri | Dono/fase |
|---|---|---|---|---|---|---|---|---|
| RA-ENG-01 (S1) | Spike Obscura fetch+CDP | binário Obscura pinado em `/tmp`; corpus público pequeno | RSS pico, startup, `networkidle`; fidelidade vs Chromium pinado; AX (`getFullAXTree`/`getPartialAXTree`+`backendDOMNodeId`) sem erro de desserialização em run pinado | harness único §5 de RUST-ENGINES; tabela + go/no-go | M | números do fornecedor não reproduzirem — é o que o spike mede | P1 | F6-prep (sem engine) |
| RA-ENG-02 (S2) | Spike OxiBrowser fetch+Ghost | idem S1, mesmo corpus | idem S1 + `native_observe/act`, ownership Ghost (bloqueio, snapshot fresco, refs invalidadas); drag de fixture via input/screencast | mesmo harness; divergência “Servo-powered”×Boa/Blitz registrada | M | input sintético/sem freeze ≠ HumanControl §7.2 — não vender como equivalente | P1 | F6-prep |
| RA-ENG-03 (S3) | Proxy/egresso Obscura+Oxi | fixture local HTTP/HTTPS/SOCKS + echo de egresso | IPs distintos por contexto/sessão, bypass, 407; WebRTC/DNS declarados como limitação ou provados | teste de egresso igual ao aceite P1-04 do ROADMAP | S | proxy global ≠ por contexto — medir, não assumir | P1 | F6-prep/F1 |
| RA-ENG-04 (S4) | Servo embedder mínimo | servoshell/WebView em VM/worktree | carrega corpus; AX via AccessKit registrado (sem iframe/ação hoje); teste Cloudflare explícito | tabela vs corpus; só avança se condições Servo de RUST-ENGINES §4-P1.3 forem satisfeitas | M | MPL-2.0 + API volátil — revisão jurídica é parte do aceite | P1 | F6-prep |
| RA-ENG-05 (S5) | Ladybird alpha headless/BiDi | VM descartável | sem crash no corpus; BiDi básico; processo-por-origem desligável; qualquer crash recorrente = no-go | soak curto do corpus; log de crashes anexado | M | alpha early-adopter — no-go é resultado válido | P1 | F6-prep |
| RA-ENG-06 (S6) | Clientes CDP chromiumoxide×chromey mínimo | spike atrás de trait, sem trocar `browse-cdp` | tempo de build dos tipos, taxa de comandos, handler/backpressure comparados; decisão só fallback | mesmo Chromium pinado; features além do mínimo desligadas | S | supply surface (cache/firewall/fetcher) — mínimo primeiro | P1 | F1/F6-prep |
| RA-ENG-07 (P6-01) | **Baseline aplicado; medição formal pendente** (re-medido @ `07b2f3c`: 1 passed 0,92 s, `4556f9c`) | `browse-cdp/tests/headless_tells.rs` + `P6-01-HEADLESS-TELLS.md` (`e87932d`) → corpus formal | % de sessões bloqueadas por tells e Raptors/host no orçamento, com corpus ≥200 sessões (risco do ROADMAP P6-01) — **baseline atual é 1 host Chrome 159, não satisfaz o corpus** | relatório medido; sem corpus, não abrir número | M | amostra pequena/fixture demais — declarar corpus no relatório | P1 | F6-prep |
| RA-ENG-08 (P6-02) | Comparativo CEF × `//content` × alternativas | documento tipo `ENGINE-EVAL` (só com gatilho 2 medido) | custo build/CI/FTE/binário/licença dos caminhos; CEF obrigatoriamente no comparativo; request contexts/CDP/sandbox medidos na versão pinada | revisão doc com números dos spikes RA-ENG-01..07 | M | abrir sem gatilho 2 = furar o desenho da fase 6; P6-03 continua decisão do operador | P1 | F6-prep |

## 5. P2 — watchlist, confiança e reavaliação

| ID | Atividade/lane | Escopo | Aceite verificável | Teste/medição | E | Risco/gatilho | Pri | Dono/fase |
|---|---|---|---|---|---|---|---|---|
| RA-P2-01 | Reavaliação trimestral de engines | Obscura/Oxi/Ladybird/Servo nos eixos de RUST-ENGINES §5 | nota curta datada: o que mudou (AX, Flank, input, IDB, licença) e se algum spike reabre | leitura de release + re-run barato dos spikes afetados | S | watchlist virar leitura infinita — só release que feche gap nomeado reabre | P2 | F6-prep |
| RA-P2-02 | `loom`/`proptest` do estado do stream | `rowse-stream/src/state.rs` (branch separada) | modelo de estados sem deadlock; transições inválidas rejeitadas em property test | `cargo test -p rowser-stream` com os novos testes | M | modelo divergir do código — extrair do código, não redesenhar no teste | P2 | F4 |
| RA-P2-03 | Baselines criterion no CI/trend | benches de RA-PERF-01 | trend por PR visível; regressão de hot path exige medição anexada no PR | CI roda bench em modo smoke/trend conforme lane | S | CI pesado — ≤4 lanes pesadas simultâneas (regra de fase) | P2 | transversal |
| RA-P2-04 | Soak longo com gates de memória | soak 1 h (`SOAK_FULL=1` existente) + contadores RA-STREAM-06 | RSS slope flat (±5% proposto), fds flat, `JoinSet` vazio, `Target.getTargets` no baseline; nenhum unbounded de produção crescendo | relatório de soak com números medidos (não fixture fake) | M | soak fake vendido como real — separar metades (kill × supervisor) como já registrado | P2 | F1 |
| RA-P2-05 | Reconexão/ticket rotativo + métricas por lease (produto) | `rowser-stream` + relay quando integrado | caos: nenhum frame duplicado, lease único, ticket antigo morre no uso; métricas por lease metadata-only | teste de caos de rede do stream-research §6 | M | replay de ticket — single-use por rotação é o aceite | P2 | F4 |
| RA-P2-06 | Chromium Rust FFI dentro de `//content` | só pós-P6-03 | — | — | — | **não executar** sem P6-03; item só registra a proibição para não virar entusiasmo | P2 | F6 (gate) |

## 6. P0/P1/P2 — perf/low-level (pesquisa 5: `RUST-PERF-LOWLEVEL.md`)

> **Status @ `4556f9c` (2026-12-15, lane `research-pf`):** **PF-P0-01 medido** (baseline release
> dos 5 hotspots com p50/p95/p99/p999, N e fixture; [`PF-P0-BASELINE.md`](PF-P0-BASELINE.md)) e
> **PF-P0-02 bloqueado** (`dhat` fora do cache offline; sem valgrind/heaptrack/perf no container;
> proxy de bytes retidos rotulado + contagem analítica [C] — nunca chamado de dhat). **Nada de
> PF-P1/P2 aplicado.** IDs `PF-*` nascem da leitura do código @ `6610597` e das
> fontes externas da nota (acesso 2026-12-15). Gargalo medido é Chrome/compositor (capture p50 ~46 ms, input p50
> 16,64 ms) [E/C], não nanossegundos de JSON/Rust — por isso baseline/alocação (P0)
> precedem qualquer troca. Release já tem LTO fat + codegen-units 1 + panic abort +
> strip; workspace em `opt-level="z"` é experimento P1, não certeza. `rowse-part`
> do brief não existe no workspace atual [C]. Sobreposição honesta: PF-P1-03 ≈
> RA-PERF-02 (`frame_encode`/`BytesMut`), PF-P1-08 ≈ RA-PERF-05 (`MAX_AX_*`),
> PF-P0-01 ≈ RA-PERF-01 (5 hotspots) — executar uma vez, fechar as duas com a medição.

### PF-P0 — medir primeiro (nada entra sem baseline)

| ID | Atividade/lane | Escopo/arquivos | Aceite verificável | Teste/medição | E | Risco/gatilho | Pri | Dono/fase |
|---|---|---|---|---|---|---|---|---|
| PF-P0-01 | **MEDIDO @ `4556f9c`** — baseline criterion dos 5 hotspots + histograma p99 input/frame | `benches/` aditivo: `browse-cdp`, `rowse-stream`, AX, imprint; hdrhistogram ou buckets próprios (criterion não dá p99) | benches rodam na lane/CI; baseline reproduzível (mediana ±5% em 2 runs ou iai); commit/data/máquina/`cpu.stat`/N registrados | `cargo bench` E0 da nota §7; p50/p95/p99/p999 com N≥1000 p/ p99 | M | nenhum (aditivo); container ruidoso/throttling — coordenar janela | P0 | F1/F3/F4 |
| PF-P0-02 | **BLOQUEADO @ `4556f9c`** — profile de alocação dhat: 1 frame screencast + 1 drag + 1 AX snapshot | harness dhat-rs (`dhat 0.3.3` [E]) nos 3 cenários | bytes/op e blocos/op por site (top 10); identifica quem domina malloc/cópia | relatório dhat anexado (esperado [P]: base64 `String`/`Value` + `encode_frame`) | S | nenhum | P0 | F1/F4 |

### PF-P1 — cortes baratos, cada um com go/no-go medido

| ID | Atividade/lane | Escopo/arquivos | Aceite verificável | Teste/medição | E | Risco/gatilho | Pri | Dono/fase |
|---|---|---|---|---|---|---|---|---|
| PF-P1-01 | Cortar `text.to_string()` e mover `params` | `browse-cdp/src/browser.rs:425-463` (parse `&text` via `Utf8Bytes` deref; `remove`/`take` do `Value` owned) | −1 a −2 cópias do payload/frame provadas por dhat; p99 sem regressão | dhat bytes/frame antes/depois (PF-P0-02) + testes `browse-cdp` | S | baixo; sem `unsafe` | P1 | F1 |
| PF-P1-02 | `params: Arc<Value>` (ou `Bytes` cru) no `CdpEvent` | `browse-cdp/src/browser.rs:444-463` + pumps consumidores (screencast/network/console) | fan-out O(1): alloc/frame −≥3 e p99 −5% com subscriber lento, RSS flat | bench/histograma PF-P0-01 + teste subscriber lento | M | médio: muda API de eventos em vários pumps | P1 | F1 |
| PF-P1-03 | `encode_frame` com `BytesMut` + prefixo reservado | `rowse-stream/src/protocol.rs:108-115` (decode JPEG após header, preencher in place, `freeze`) | 0 cópia integral extra/frame; p99 sem regressão (fecha RA-PERF-02 com esta medição) | bench `frame_encode` antes/depois | S | baixo | P1 | F4 |
| PF-P1-04 | Base64 do HITL fora da worker acima do threshold | `browse-page/src/hitl.rs:363` (`STANDARD.encode` inline hoje); mesmo threshold 128 KiB do screencast | worker livre em frames grandes; p95 comando CDP sem regressão; p99 HITL registrado | bench encode + testes hitl/stream | S | overhead handoff em frame pequeno — threshold documentado | P1 | F4 |
| PF-P1-05 | `opt-level=3` por pacote quente; medir binário | `[profile.release.package.*]` p/ `browse-cdp`, `rowser-stream`, `browse-core` (workspace `"z"` hoje; deps quentes já em 3) | ≥1,1× mediana nos benches nomeados, p95 não pior, binário ≤+10%; senão no-go documentado | E2 da nota §7 (build × PF-P0-01) | S | binário maior; `"z"` pode custar runtime [E] — medir, não presumir | P1 | F1/F4 |
| PF-P1-06 | Experimento alocador global (mimalloc → tikv-jemalloc) | binário de bench primeiro (`#[global_allocator]`), produto só com go | p99 −10% **ou** RSS −10% com throughput igual; senão manter glibc | E3: PF-P0-01 + RSS por processo (Rust ≠ RSS Chrome) | M | RSS pode subir (jemalloc purga/THP [E]); nunca esperar queda do RSS do Chrome | P1 | F1 |
| PF-P1-07 | `AxNode.bounds: Option<Rect>`; `FrameHeader.kind` sem `String` | `rowse.rs:527-535` (`Option<Value>` mapa hoje); `protocol.rs:91-106` (`kind: String="frame"`) | menos alloc/AX e/frame; bench `ax_prune` bytes/nó sem regressão de formato | bench ax_prune + testes snapshot/stream | S | baixo; serializar `Rect` só na saída | P1 | F3/F4 |
| PF-P1-08 | `MAX_AX_BYTES`/`MAX_AX_NODES` por snapshot + reserva RAII — **caps APLICADOS @ `a269f65`** (fecha RA-PERF-05); reserva RAII **não feita** | `rowse.rs` (`collect_ax`); reserva no estilo `PackLimits` se medida | estouro = erro tipado (sem OOM/truncamento silencioso de nó acionável); RSS flat no soak | teste estouro fixture grande + snapshot normal sem regressão | S | cap calibrado com corpus P3, não por chute | P1 | F3 |

### PF-P2 — só com perfil/gatilho (fechar como “não fazer” é sucesso)

| ID | Atividade/lane | Escopo/arquivos | Aceite verificável | Teste/medição | E | Risco/gatilho | Pri | Dono/fase |
|---|---|---|---|---|---|---|---|---|
| PF-P2-01 | `ax_state`/`ax_text` com `&str`/`SmallVec`; adjacência `ax_depths` sem `Vec`/nó | `rowse.rs:545-565,585-591`; `coords.rs:81-96`; `server.rs:824-832` | `ax_prune` ≥1,3× (hipótese −20% [P]) | bench PF-P0-01 | S | `SmallVec` pode ser levemente mais lento [E] — bench obrigatório | P2 | F3 |
| PF-P2-02 | FxHash em `Pending`/índices AX internos | `browser.rs:353`, `rowse.rs:578,617,883-895` | hash some do perfil; chaves externas de página continuam hasher de qualidade (HashDoS) | perfil antes/depois | S | só chaves internas confiáveis | P2 | F1/F3 |
| PF-P2-03 | sha256 via `sha2` (SHA-NI) no lugar do hand-rolled + hex sem `format!` | `browse-core/src/sha256.rs:32-63`; dep `sha2` já no workspace | bench sha256 1 MB ≥1,5× | bench micro | S | baixo | P2 | F2/F5 |
| PF-P2-04 | Header binário fixo via `zerocopy` | `rowser-stream/protocol.rs` `FrameHeader` JSON ~200 B hoje | só abrir se header >5% do `frame_encode` (hoje ~0,2% de frame ~100 KB [C]) | perfil PF-P1-03 | M | formato/unsafe novo sem ganho medido = não fazer | P2 | F4 |
| PF-P2-05 | `rkyv`+`memmap2` p/ índice gravação/HAR/fixtures AX | artefatos imutáveis grandes em disco (nunca frame path nem imprint cifrado) | caso concreto + bench de load; arquivo truncável = risco SIGBUS, só imutável | bench load vs JSON atual | M | formato novo + `unsafe`; P2 com caso real | P2 | transversal |
| PF-P2-06 | Arena bumpalo p/ parse transitório AX/tokens | parse 100% transitório (estimativa de tokens/filtro); **não** p/ cache AX que sobrevive | `ax_prune` ≥1,3× | bench PF-P0-01 | M | `!Sync`/lifetime novo; `serde_json` sem allocator custom em stable [E] | P2 | F3 |
| PF-P2-07 | `rtrb`/memfd IPC de frames **só** com processo separado | fronteira futura stream/recording ↔ relay (hoje Chrome não expõe shm; payload já é `Arc`) | só com fase 6 ou split de processo + gate de segurança (validação tamanho/permissões/fd por lease) | desenho + bench entre processos | L | shm = fronteira de segurança; sem gatilho, não fazer | P2 | F6 |
| PF-P2-08 | Spike isolado io_uring p/ recording/imprint store | `/tmp` com perfil seccomp próprio; comparar `spawn_blocking`+fsync | ganho ≥10% p99 fsync ou **no-go** (default) | spike E8 da nota §7 | M | `io_uring_*` bloqueado seccomp default Docker/containerd [E]; `tokio-uring`/`monoio`/`glommio` parados 2024 [E] | P2 | transversal |

**Não fazer agora (PF):** trocar runtime p/ io_uring/monoio/glommio; alocador global
sem bench/esperando RSS do Chrome cair; SIMD/`unsafe` custom onde crate já cobre
(`base64` Simd AVX2/NEON, `sha2` SHA-NI, `png`/`fdeflate`/`simd-adler32`/`crc32fast`
em opt-level 3; `std::simd` segue nightly em 2026 [E]); `zerocopy`/`rkyv` p/ JSON
pequeno; shm entre Raptors/Chrome sem gate; FFI/CEF/`//content` antes de P6-03;
`Arc<Vec<u8>>`→`Bytes` por inércia; Rayon/crossbeam/flume sem caso medido.

## 7. P0/P1/P2 — LLM/agents/MCP (pesquisa 6: `RUST-LLM-AGENTS.md`)

> **Status @ `803902f` (2026-12-15): LA-P0-01/02/04/05 aplicados/auditados/medidos; LA-P0-03 medido
> (corpus 12 páginas, alvo provisório `o200k`; `chars/4` erra 42,88% no AX → LA-P1-03 disparado).**
> Server MCP próprio já stdio 2 eras (`2025-11-25`…`2024-11-05` + `2026-07-28`
> discover/_meta) + skills SEP-2640 via instalador opencode/Claude/Codex/etc.; sem
> HTTP/OAuth. Contagens default 35/36 e flag ON 46/47 **medidas via `tools/list` real**
> (stdio `--tools all` + extensão fake, Labs `pdf` off/on; superfície `plain` do OpenCode
> tem menos — `execute` fora — e não foi medida). Nenhum spike S1–S7 compilado. Resta:
> budget `chars/4` (`maxTokens*4`) sem tokenizer real/modelo-alvo (LA-P0-03).

### LA-P0 — adotar agora (sem trocar plataforma)

| ID | Atividade/lane | Escopo/arquivos | Aceite verificável | Teste/medição | E | Risco/gatilho | Pri | Dono/fase |
|---|---|---|---|---|---|---|---|---|
| LA-P0-01 | **APLICADO @ `c00ac0f`** — completar `outputSchema` faltantes (`ax_snapshot`/`vault_fill`/`human_control`) | `browse-core` helper `output_schema`/`schema_mismatch` (`lib.rs:548-562,810-825`); `ax_snapshot` `rowse.rs:837`, `vault_fill` `:3085`, `human_control` `human_control.rs:399` (hoje `None`; `act`/`hunt` já têm) | `structuredContent` validado no subset (type/properties/required); erro de forma = `isError:true` genérico, nunca panic; default 35/flag OFF intactos | teste schema por tool (`schema_mismatch`) + suíte relay existente | M | schema estrito demais rejeitar chave extra legítima — manter semântica loose (“may carry more keys”) | P0 | F3/F4/F5 |
| LA-P0-02 | **AUDITADO sem mudança @ `c00ac0f`** — já separado: toda falha de tool vira resultado `isError:true`; só parse/método/URI viram erro JSON-RPC; teste MCP cobre tool desconhecida vs protocol errors — separar erro tool-level ≠ protocol-level | `browse-core` `ToolOutput`/`isError` (`lib.rs:791-808`) + dispatch `browse/src/mcp.rs` (referência `rmcp` [E]) | request inválido ≠ tool que rodou e falhou: um vira erro de protocolo opaco, outro `isError:true` visível ao usuário | unit: request malformado vs tool com erro; sem regressão nos clientes atuais | M | cliente que hoje lê todo erro como tool pode mudar leitura — teste por surface | P0 | F1 |
| LA-P0-03 | **MEDIDO @ `2a20502`** (2026-12-15) — modelo-alvo **provisório** `o200k_base`/GPT-4o + bench S3 no corpus P3-09; decisão final do alvo = operador/cliente; `maxTokens*4` continua até lá | decisão operador/cliente registrada; corpus AX 12 págs versionado (P3-09); comparar `chars/4` vs `tiktoken-rs` vs HF `tokenizers` | erro % mediana/p95: AX `chars/4` 42,88%/46,01% vs o200k; HTML 10,48%; mediana de redução 92,30% — [`PERCEPTION-TOKENS.md`](PERCEPTION-TOKENS.md) | bench S3 da nota LLM §5 (mesmo corpus, 3 contadores) | M | modelo-alvo multi-modelo/troca invalida bench — registrar modelo+tokenizer+data | P0 | F3 (P3-09) |
| LA-P0-04 | **MEDIDO @ `c00ac0f`** — conformance S7 + contagens reais via `tools/list` (stdio `--tools all`: OFF 35/36, ON 46/47, Labs off/on; bate com docs; `plain` tem menos, não medida) | suíte fixa: eras `initialize` + `2026-07-28` discover/_meta, skills SEP-2640, surfaces `plain`/`execute`/`all` | casos verdes; **35/36 OFF e 47/46 ON conferidos via listagem real** (hoje derivado [C]); pré-requisito de LA-P1-01/02 | suíte S7 antes/depois de qualquer troca de SDK | M | sem isto, troca de SDK não tem paridade mensurável | P0 | F1 |
| LA-P0-05 | **MANTIDO @ `c00ac0f`** — manter server próprio como contrato público (guarda de decisão); nenhum SDK promovido | nenhum SDK agente/MCP novo no workspace (`rmcp`/`rust-mcp-sdk`/Rig/Swarms/`llm` só em spike LA-P1-*) | nenhuma dep promovida sem spike+paridade; 35 default/protocolo v3/flag OFF intactos; libs terceiros nunca no nome da tool | review de diff + LA-P0-04 verde | S | troca por estética reescreve relay/skills/surfaces já funcionais | P0 | transversal |

### LA-P1 — com gatilho medido (spike antes de dependência; escolher ≤1 SDK HTTP)

| ID | Atividade/lane | Escopo/arquivos | Aceite verificável | Teste/medição | E | Risco/gatilho | Pri | Dono/fase |
|---|---|---|---|---|---|---|---|---|
| LA-P1-01 | Spike `rmcp` 3.14.0 (S1) | worktree/`/tmp` isolado: structs serde+`schemars` p/ `act`+`hunt`; stdio mínimo + Streamable HTTP local (Apache-2.0, MSRV 1.88 [E]) | schema publicado byte-comparável ao atual; `initialize`+`server/discover`; paridade erro tool/protocol; latência p95 `tools/list` sem regressão vs server próprio | harness S1/S7 (LA-P0-04) | M | custo de reescrever mantendo relay/skills; promover só com paridade medida | P1 | F1 |
| LA-P1-02 | Spike `rust-mcp-sdk` 2.1.1 (S2) | mesmo harness S1, Axum (MIT, MSRV 1.89 [E-declarado]; 2.x só `2026-07-28` stateless, 1.x LTS `2025-11-25`) | idem S1 + handshake OAuth local rejeitando token de outra audiência/jaula (`aud`/`iss`); decisão: escolher **0 ou 1** SDK, nunca os dois | harness S1/S2/S7 | M | API rápida (0.8→2.1 em 2026); claims “Tier1/100% conformance” são do fornecedor, não medidos [E-declarado] | P1 | F1 |
| LA-P1-03 | Tokenizer real **GATILHO DISPARADO** (erro AX 42,88% >15%, `2a20502`) — **não iniciado**; só com decisão do modelo-alvo (S3→promoção) | HF `tokenizers` do modelo-alvo (preferir) ou `tiktoken-rs` 0.5.9 se OpenAI; cache 1 tokenizer por vez, fora do caminho quente de frame; nunca rede em `collect_ax` | go só se erro mediano >15% no corpus AX **e** p95 <~1% do snapshot (limiar [P] da nota); RSS do `tokenizer.json` versionado medido | resultado LA-P0-03 anexado | M | artefato externo/versionamento; contagem final do prompt continua do cliente | P1 | F3 |
| LA-P1-04 | `rstructor` só harness derive-only (S4) | extração/classificação de texto de agente em fixture (sem página real); build `default-features=false, features=["derive"]` primeiro (MIT 0.6.0 [E]) | % válido 1ª tentativa e após retry com teto explícito; custo tokens do re-ask; no-go se retry virar loop | harness S4 offline/mock | S | crate 1 autor/downloads pequenos; suporte structured-output varia por provedor — medir por provedor; nunca parser de página/comando | P1 | transversal (harness) |
| LA-P1-05 | Gateway LLM **só** multi-provider + redação (S6) | candidato fora do opencode; fixture PII/segredo em prompt+resposta; revisão de licença do componente usado | gatilho: ≥2 provedores fora do opencode **e** 0 ocorrências em trace/log persistido; cache semântico desligado com dado de página; licença aprovada (atenção ELv2≠OSI) | teste S6 da nota LLM §5 | M | LangDB→vLLora: ELv2 no principal [E]; redação do relay (`SECURITY.md` §2) já existe na camada certa — gateway não substitui `rowser-vault` | P1 | transversal |
| LA-P1-06 | Fuzz prompt-injection (S5) | páginas-fixture com instruções em AX/texto contra `act`/`hunt`/`execute` guardado | 0 comandos derivados de texto de página (sem `backendNodeId` válido/recheck); qualquer execução = no-go/correção antes de promover schema novo | fixture + suítes `act`/`hunt_tool`/`execute_secret_guard` | M | página é dado não confiável — delimitar dado×instrução no cliente | P1 | F1/F3 |

### LA-P2 — nunca / só com gatilho externo

| ID | Atividade/lane | Escopo/arquivos | Aceite verificável | Teste/medição | E | Risco/gatilho | Pri | Dono/fase |
|---|---|---|---|---|---|---|---|---|
| LA-P2-01 | Candle/mistral.rs fora do browser/relay | inferência local, se um dia, processo separado com pesos fora do binário | — (proibição registrada; reabrir só com caso offline medido) | — | — | dependência pesada (CUDA/Metal/WASM, pesos GB) no lugar errado; versões mistralrs divergentes [E] | P2 | — |
| LA-P2-02 | Nunca furar P6-03 / trocar default / vazar contexto | 35 tools default + flag OFF; cache semântico de prompt com dado de página; chave de provedor LLM em tool arg/página/log | — | review de diff | — | cada item é regressão de contrato/segredo documentada na nota LLM §3.5/§4-P2 | P2 | transversal |
| LA-P2-03 | Não construir sobre MCP deprecated; não escrever parser SSE próprio | sampling/roots/logging (deprecated SEP-2577 [E]); SSE futuro via parser pronto (`eventsource-stream`/`sse-stream`) | — | — | — | superfície morta do protocolo / parser artesanal sem backpressure | P2 | F1 |
| LA-P2-04 | HTTP remoto Streamable HTTP + OAuth só com cliente externo | `2026-07-28` stateless, OAuth 2.1 resource-server (`aud`=Rowser, `iss` estrito, escopo por surface `plain`≠`execute`); nunca SSE legado puro | depende de LA-P0-04 + escolha única LA-P1-01/02 | handshake S2 | M | HTTP sem OAuth aud/iss = superfície nova; session-id MCP ≠ principal OAuth | P2 | F1 |

## 8. Como usar este backlog

1. Orquestrador da fase cria `CONTRACT.md` por lane apontando para os IDs RA-*
   da tarefa, com arquivos donos e gates comuns acima; resultado volta como
   report + teste nomeado no aceite.
2. Tarefa sem medição anexada **não** fecha se o aceite é numérico
   (RSS flat, ≥1,3×, `dropped>0`, % de tells, paridade ≥95%).
3. Se a medição reprovar a proposta (ex.: bench <1,3×, spike com crash
   recorrente), fechar como “não fazer” com a tabela anexada — isso é sucesso
   de lane, não falha.
4. IDs RA-PERF-02/03 e RA-ENG-04..08 têm gatilho: sem o gatilho de
   `RESEARCH-SYNTHESIS.md` §3, ficam em fila, não em execução.
5. IDs `PF-*` (§6) e `LA-*` (§7) idem: PF-P0 e o restante de LA-P0 (LA-P0-03
   tokenizer/modelo-alvo) são medição/decisão barata e precedem PF-P1/LA-P1; spike PF/LA sem tabela go/no-go anexada não fecha, e
   reprovação vira “não fazer” documentado (sucesso de lane). Sobreposições
   PF-P1-03↔RA-PERF-02, PF-P1-08↔RA-PERF-05 e PF-P0-01↔RA-PERF-01: uma medição
   só, dois IDs fechados com a mesma evidência.
