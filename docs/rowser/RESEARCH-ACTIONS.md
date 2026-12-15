# Rowser — Backlog acionável das pesquisas (engines + style/streaming)

> Traduz `RUST-ENGINES.md` e `RUST-STYLE-STREAMING.md` (e, por elas, as 4 pesquisas
> cruzadas em `RESEARCH-SYNTHESIS.md`) para tarefas executáveis por lane.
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
>   fds/threads, 0 zumbis/permits); soak 1 h `SOAK_FULL=1` manual **não rodado**.
> - **RA-STYLE (P0-R4 core) aplicado** em `8d88f86` (merge `0e3ce14`): edition 2024,
>   toolchain/rustfmt, lints core. **Pendentes** RA-STYLE-01..08: MSRV/`rust-version`,
>   `pedantic`, `missing_docs`, `unreachable_pub`, `allow_attributes`, `#[non_exhaustive]`,
>   `# Errors`, auditoria `unwrap`/`expect` (nenhum marcado aplicado sem medição nova).
> - **RA-ENG-07 (P6-01 baseline) aplicado** em `e87932d`: tells medidos em 1 host Chrome 159
>   ([`P6-01-HEADLESS-TELLS.md`](P6-01-HEADLESS-TELLS.md)); corpus formal ≥200 sessões
>   **pendente**; mitigação não aplicada. RA-ENG-01..06/08, RA-PERF-* e RA-P2-* seguem
>   **pendentes/gatilhos** (§3–§5). **P6-03 intocado** — nada aqui abre o gate da fase 6.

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
| RA-PERF-05 | Caps AX (`MAX_AX_BYTES`/`MAX_AX_NODES`) | `browse-relay/src/rowse.rs` (cache AX), snapshot/act | estouro vira erro tipado (não OOM nem truncamento silencioso de nó acionável); cap por snapshot e por aba | teste estourando cap com fixture grande; snapshot normal sem regressão | S | cap baixo demais corta página legítima — valor calibrado com corpus P3 | P1 | F3 |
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
| RA-ENG-07 (P6-01) | **Baseline aplicado; medição formal pendente** | `browse-cdp/tests/headless_tells.rs` + `P6-01-HEADLESS-TELLS.md` (`e87932d`) → corpus formal | % de sessões bloqueadas por tells e Raptors/host no orçamento, com corpus ≥200 sessões (risco do ROADMAP P6-01) — **baseline atual é 1 host Chrome 159, não satisfaz o corpus** | relatório medido; sem corpus, não abrir número | M | amostra pequena/fixture demais — declarar corpus no relatório | P1 | F6-prep |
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

## 6. Como usar este backlog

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
