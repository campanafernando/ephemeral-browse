# Rowser — Style/API guidelines, async streaming/backpressure, paralelismo CPU-bound e memória/zero-copy

> Nota consolidada (lane `research-docs`, 2026-12-15), a partir de
> `rust-style-streaming-research.md` (400 linhas) + `rust-style-streaming-research-report.md`,
> cruzada com `rust-research-report.md` e `stream-research.md`.
> Somente documentação: nenhum código compilado/medido nesta lane.
> Fontes acessadas em **2026-12-15** (URLs na §8).
> Marcadores: **[E]** evidência externa lida na fonte · **[C]** código/doc local lido ·
> **[P]** proposta/estimativa. Separação [E]/[C]/[P] é obrigatória ao aplicar: o que for
> **[P]** só entra com medição (criterion/soak) anexada. Linhas de código citadas da
> pesquisa são pré-P0-R4; após o `cargo fmt` global, re-localizar por símbolo (ver §1.3).
> Estado real aplicado/pendente: ver `RESEARCH-SYNTHESIS.md` §4 e `RESEARCH-ACTIONS.md`.

## 1. Sumário executivo e critérios

### 1.1 Conclusões

1. **Base de estilo boa onde já aplicada**: edition 2024 + resolver 3, `panic = "abort"` em
   release, crates novas `rowser-*` com `#![deny(unsafe_code)]`/`#![forbid(unsafe_code)]`,
   erros tipados com `thiserror` e doc de módulo explicando invariantes **[C]**.
2. **O que falta é mecânico e barato**: `rust-version`/MSRV, `rust-toolchain.toml` pinado
   contra MSRV, lints de workspace completos, `#[non_exhaustive]` em enums públicos de
   erro e seções `# Errors` (hoje **zero** nos `rowser-*`, apesar de 87 `#[must_use]`) **[C]**.
3. **`unwrap`/`expect` não são zero**: 6 em `browse-relay/src/rowse.rs`; 147 nos
   `rowser-{pack,raptor,vault,flare}/src` (inclui `#[cfg(test)]`; auditar por crate) **[C]**.
   Com `panic = "abort"` em release, `expect` frouxo de produção **aborta o processo**
   (não vira `JoinError`) **[C]**.
4. **Streaming de produto acerta o essencial**: `rowser-stream` — `watch` latest-only para
   frames, saída limitada a 32 com `try_send`, ack 8, pump de pointer com fila 8 + slot
   coalescido, `Mutex` de sessão só em trecho síncrono **[C]** (crate em branch separada;
   ver §3.2 e `RESEARCH-SYNTHESIS.md`).
5. **Unbounded restantes estão no caminho CDP**: writer WS (`browser.rs`), frames de
   screencast (`screencast.rs`), eventos `Network`/`Console`, host QuickJS e saída do
   link do relay **[C]**.
6. **Maior risco de memória não é o JPEG**: é o `broadcast(8192)` de `CdpEvent { params:
   serde_json::Value }` por conexão WS somado a `max_message_size(512 MiB)` — subscriber
   lento + frames grandes seguram muito mais que o frame atual **[C]**.
7. **`Arc<Vec<u8>>` para JPEG imutável é a escolha certa** e já é usada (`ScreencastFrame`,
   `FrameData`, recording) **[C]**. `bytes` (`Bytes`/`BytesMut`) só compensa onde há
   fatiamento/visões parciais; `bytes 1.12.1` já está no lockfile via `browse-relay` **[C]**.
8. **CPU-bound já tem fronteira em parte**: `spawn_blocking` em imagem (`raster.rs`) e em
   escrita/ffmpeg (`browse-capture`) **[C]**. Faltam decode do screencast e encodes
   base64 de HITL **[C]**.
9. **Rayon ainda não é dependência** (nem `crossbeam`/`flume`) **[C]**. Recomendação:
   **não adicionar** antes de benchmark com ganho; quando entrar, pool dedicado +
   `spawn_blocking`, nunca `par_iter` direto numa worker Tokio **[P]**.
10. **Toolchain**: em 2026-12-15 o stable é **1.100.1** (2026-11-27); 1.99.0/1.99.1 são de
    2026-10-01/15 **[E]**. Edition 2024 é a vigente desde 1.85 (2025-02-20) **[E]**:
    declarar MSRV e testar nela, sem fixar “latest” como MSRV **[P]**.

### 1.2 Critérios: adotar agora × depois × evitar

| Faixa | Itens |
|---|---|
| **Adotar agora** | canal limitado em toda borda de evento de browser; `watch` para estado latest-only; `mpsc` para comandos; `spawn_blocking` em CPU/blocking > ~1 ms; `std::sync::Mutex` só em seção curta sem `.await`; erro tipado em lib, `anyhow` na borda; `Arc<Vec<u8>>`/`Bytes` para payload imutável; `#[expect(..., reason)]` em código novo; documentar capacidade e política de descarte ao lado de cada constante de canal. |
| **Depois (com medição)** | `bytes` no caminho CDP/frame inteiro; pool Rayon dedicado para imagem/AX/hash; janela de crédito fim-a-fim no ack; pool de memória por Hunt/Raptor; reconexão com ticket rotativo e métricas por lease. |
| **Evitar** | `unbounded_channel` para evento de browser; `Arc<Mutex<State>>` atravessando `.await`; clonar `serde_json::Value` grande para N subscribers; `rayon::par_iter` dentro de `async` sem `spawn_blocking`; `block_in_place`; controle de fluxo por panic em release; nova crate de canal (`flume`/`crossbeam`) sem necessidade MPMC/blocking concreta. |

### 1.3 Baseline verificada na consolidação (worktree `research-docs` @ `0e3ce14`)

Verificação direta do código @ `0e3ce14` (pós-P0-R4), para não confundir proposta com fato:

- **Aplicado (P0-R4)**: `rust/rust-toolchain.toml` pin `1.99.1` + componentes
  `rustfmt`/`clippy`; `rust/rustfmt.toml` (`edition=2024`, `max_width=160`,
  `use_small_heuristics="Max"`, escolhido por churn medido); `[workspace.lints]` core
  (§2.3) nos 13 crates via `[lints] workspace = true`. Gates reportados na lane P0-R4:
  `cargo fmt --all -- --check` exit 0; `cargo clippy --workspace --all-targets --locked
  -- -D warnings` exit 0; testes com 1 falha pré-existente provada em HEAD limpo
  (`spawn_raptor` surface/`"act"`) + 1 ambiental de disco — detalhe em
  `RESEARCH-SYNTHESIS.md` §4 **[C]**.
- **Ainda ausente @ `0e3ce14`**: `rust-version`/MSRV (grep vazio), `#[non_exhaustive]`
  (0), seções `# Errors` (0), grupos `pedantic`/`missing_docs`/`unreachable_pub`/
  `allow_attributes` (medidos e diferidos no P0-R4: ~3.340 warnings únicos em lib) **[C]**.
- **Hotspots P0 ainda presentes @ `0e3ce14`** (linhas atuais, pós-fmt):
  `browse-cdp/src/browser.rs:345` `max_message_size(512 MiB)`,
  `:351` writer WS `mpsc::unbounded_channel`,
  `:352` `broadcast::channel(8192)`, `:737` segundo `broadcast(4096)`;
  `browse-cdp/src/lib.rs:665` `broadcast(2048)`;
  `browse-cdp/src/screencast.rs:23` frames `unbounded`, `:41` `tokio::spawn` por frame
  (ack), `:93` `base64::decode` inline;
  `browse-cdp/src/network.rs:462` e `console.rs:76` unbounded;
  `browse-relay/src/handshake.rs:340`, `link.rs:434` saída relay unbounded;
  `browse-script/src/host.rs:115` engine→host unbounded;
  `browse-page/src/hitl.rs:363` `base64::encode` inline na worker **[C]**.
- **Deps @ `0e3ce14`**: sem `rayon`/`crossbeam`/`flume` (grep `Cargo.toml` vazio);
  `bytes = "1"` só em `browse-relay/Cargo.toml:22` **[C]**. Na pesquisa pré-P0-R4 o
  lockfile trazia `tokio 1.54.1`, `tokio-tungstenite 0.27` (+0.24 dev), `base64 0.22`+`0.23`,
  `bytes 1.12.1`, `hyper 1.12`, `rquickjs 0.14` **[C]**.
- Ecossistema em 2026-12-15: `rayon 1.12.0`, `crossbeam 0.8.5`, `flume 0.12.0`,
  `bytes 1.12.2`, `tokio-tungstenite 0.30.0`, `hyper 1.13.1` **[E]** (docs.rs, §8).
  MSRV individual não foi verificada **[P]**.

## 2. Style/API design

### 2.1 Regras aplicáveis ao Rowser

| Regra | Fonte | Aplicação |
|---|---|---|
| 4 espaços, ≤100 colunas (guia), block indent, trailing comma, sem trailing whitespace | Rust Style Guide **[E]** | todo crate; `rustfmt` — nota: workspace pinou `max_width=160` por churn medido no P0-R4 **[C]**, divergência registrada em `RESEARCH-ACTIONS.md` (RA-STYLE-*) |
| `///` para item, `//!` só módulo/crate, doc antes de atributo, um único `derive` | Rust Style Guide **[E]** | APIs públicas |
| Naming RFC 430; `as_`/`to_`/`into_`; getter sem `get_` | API Guidelines C-CASE/C-CONV/C-GETTER **[E]** | tipos Rowser |
| Traits comuns, `Debug` em todo tipo público, erro bem-comportado e `Result` documentado | C-COMMON-TRAITS/C-DEBUG/C-GOOD-ERR/C-FAILURE **[E]** | erros, handles, snapshots |
| Validar argumentos; campos privados; `#[non_exhaustive]` em enum público | C-VALIDATE/C-STRUCT-PRIVATE + Google **[E]** | configs e erros |
| `&[T]`/`&str`, não `&Vec<T>`/`&String`; `enum` no lugar de `bool` | Google Rust Style Guide **[E]** | assinaturas |
| Evitar `Rc`/`Arc`; preferir borrow a clone profundo | Google **[E]** | hot path |
| `expect` em vez de `unwrap`; `# Safety` + `// SAFETY:` | Google **[E]** | init/teste/FFI |
| Sem glob import; um módulo por `use` | Google **[E]** | todos |

### 2.2 Estado medido (pré-P0-R4) × estado atual

| Regra | Estado pré-P0-R4 [C] | Estado @ `0e3ce14` [C] |
|---|---|---|
| edition 2024 + resolver 3 | feito | feito (`rust/Cargo.toml`) |
| `panic = "abort"` release | feito | feito; per-package `opt-level=3` para deps quentes (png, serde_json, base64, rquickjs-sys…) |
| `unsafe` policy | parcial: `deny`/`forbid` só nos `rowser-*` novos; legado com `unsafe` de libc | inalterado pelo P0-R4; nenhum `unsafe` novo na lane |
| Erros tipados | bom nos novos (`IsolatedContextUnavailable`, `OpenBaoError`, `LimitError`) | inalterado |
| `#[non_exhaustive]` em enum público | **ausente** nos `rowser-*` | **ausente** (grep 0) |
| `# Errors`/`# Panics`/`# Safety` | **zero** nos `rowser-*` | **zero** (grep 0) |
| `#[expect]` × `#[allow]` | 1 uso novo; 9+ `#[allow]` legados | conversões `allow`→`expect(reason)` em 6 arquivos (sites `too_many_arguments`/`dead_code`); restam 4 `#[allow]` documentados (3× `secret.rs` de lane ativa + 1× `unused_imports` onde `expect` não atravessa lib+test) **[C]** |
| `unwrap`/`expect` | 6 em `rowse.rs`; 147 nos `rowser-*` (inclui testes) | não recontado integralmente; pendência de auditoria `[P]` |
| `#[must_use]` | bom: 87 usos | — |
| MSRV/toolchain/rustfmt/lints | **ausente** | toolchain+rustfmt+lints core **feitos** (P0-R4); MSRV ausente; `pedantic`/`missing_docs`/`unreachable_pub`/`allow_attributes` diferidos com medição **[C]** |

### 2.3 Melhorias concretas (propostas [P], salvo onde marcado [C])

1. **Toolchain/MSRV declarado**: `rust-version` no `[workspace.package]` medida com a
   menor versão que o deploy aceita, não “latest”; 1.85 é o piso da edition 2024, mas
   dependências atuais pedem mais — medir com `cargo msrv`. Revisitar o pin `1.99.1`
   contra a decisão de MSRV (style research recomenda declarar MSRV, não fixar 1.99).
2. **Lints de workspace restantes** **[P]**: `pedantic` warn, `missing_docs` warn
   (começar por `rowser-*`), `unreachable_pub` warn, `allow_attributes` deny (força
   `#[expect(reason)]`) — habilitar por crate/onda, zerando por grupo; `restriction`
   não em bloco. Já ativos: `correctness`/`suspicious` deny, `perf` warn,
   `await_holding_lock`/`await_holding_refcell_ref` deny, `dbg_macro`/`todo`/
   `unimplemented` deny, `unsafe_op_in_unsafe_fn` deny, `rust_2018_idioms` warn **[C]**.
3. **`#[non_exhaustive]`** nos enums de erro públicos (`RaptorError`, `HuntError`,
   `LimitError`, `PackError`, `OpenBaoError`, `FlareError`, `FillError`) — vão crescer.
4. **`# Errors`** em toda `fn` pública que retorna `Result`; **`# Panics`** onde há `expect`.
5. **IDs como newtype** (`RaptorId`, `HuntId`, `TaskId`): hoje são `String` em vários
   pontos **[C]**; migração incremental nos limites de crate **[P]**.
6. **`expect` policy explícita**: permitido em init/teste com mensagem do que quebrou,
   proibido em request path. Com `panic = "abort"`, um `expect` frouxo aborta o processo.
7. **`rustfmt`**: manter config única de workspace; divergência 100 (guia) × 160
   (pinado medido) é decisão registrada, não falha silenciosa — revisitar só com medição nova.

### 2.4 Review checklist para PRs/lanes Rowser

- [ ] Novo canal é limitado, com capacidade justificada e política de descarte + contador?
- [ ] Guard de `Mutex`/`RefCell` nunca cruza `.await` (clippy + revisão)?
- [ ] CPU > ~1 ms ou I/O bloqueante está em `spawn_blocking`/thread dedicada?
- [ ] API pública: newtype onde há ambiguidade, `&[T]`/`&str`, erro tipado
      `#[non_exhaustive]`, `# Errors`?
- [ ] Segredo nunca em `Debug`/`Display`/log/erro; `zeroize` no drop?
- [ ] Toda task tem dono (`JoinSet`/`JoinHandle`/`AbortHandle`) e token de cancelamento?
- [ ] `unwrap`/`expect` só em init/teste com razão; nenhum `panic!` de entrada do usuário?
- [ ] Buffer novo tem cap (`MAX_*`) e caminho de erro tipado em vez de OOM?
- [ ] `cargo fmt --check`, `clippy -D warnings`, testes com Chrome real (`--test-threads=1`)?
- [ ] Hot path mudou? Anexar medição (criterion) antes/depois.

## 3. Streaming assíncrono e backpressure

### 3.1 Modelo de tarefas **[C]** (símbolos atuais; linhas pré-fmt na pesquisa)

```text
CDP WS reader (WsConnection)
  └─ broadcast(8192) CdpEvent { method, params: Value, session_id }   browser.rs
       ├─ CdpTabDriver pump ──► broadcast(2048) PageEvent             lib.rs
       ├─ screencast subscriber ──► mpsc UNBOUNDED ScreencastFrame    screencast.rs
       │      └─ FrameHub watch<Option<Arc<FrameData>>> (latest-only) rowser-stream (branch separada)
       ├─ Network/Console collectors ──► mpsc UNBOUNDED               network.rs, console.rs
       └─ command replies ──► oneshot por id                          browser.rs
WS writer ◄── mpsc UNBOUNDED Message                                  browser.rs
rowser-stream: out mpsc(32) ──► WS writer; input WS ──► pointer mpsc(8) + MoveSlot watch ──► CDP
relay link: out mpsc UNBOUNDED Message                                handshake.rs, link.rs
QuickJS: engine ──► mpsc UNBOUNDED ToHost; host ──► std mpsc Settle   host.rs, engine.rs
```

### 3.2 O que já está bom (não inflar)

- `rowser-raptor` (**merged**): submit/control limitados, `watch` de snapshot/exit,
  `JoinSet`, árvore de cancelamento, `QueueFull` tipado. Verificado @ `0e3ce14`:
  `rowser-raptor/src/actor.rs:204-209` `mpsc::channel(config.queue)` + `watch::channel` **[C]**.
- `rowser-pack` (**merged**): semáforos RAII 16/32/128 com ordem fixa, `JoinSet`+`Barrier`,
  `CollectAll`/`FailFast`, timeout e drain **[C]**.
- `rowser-stream` (**branch separada** `rowser-stream` @ `1abf27f` + evolução não
  mergeada na integração): `FrameHub` `watch` latest-only (publicar nunca bloqueia;
  consumidor lento pula intermediários), saída 32 com `try_send` (frame dropa, controle
  não), input ordenado 8 + slot coalescido, ack 8, `Mutex` de sessão só em trecho
  síncrono **[C]**. Não é parte da árvore `research-docs` @ `0e3ce14` — merge/integração
  relay/MCP atrás de flag é pendência (ver `RESEARCH-SYNTHESIS.md`).
- Gravação `sync_channel(30)` + `try_send` + contadores, writer em thread; imagem em
  `spawn_blocking` (`raster.rs`) **[C]**.
- Correlação com `rust-research-report.md` §2.1–2.4 **[C]**: ator por Raptor dono da
  sessão CDP, Pack nunca espera página, semáforos separados por recurso, Hunt =
  `JoinSet`+`Barrier`, cancelamento em árvore Pack→Hunt→Raptor (no código atual o
  cancel token do `rowser-raptor` é próprio pai→filho, sem `tokio-util` — divergência
  consciente e registrada na nota da Fase 1).

### 3.3 Hotspots e achados (severidade da pesquisa [P]; presença @0e3ce14 verificada [C])

| # | Local atual @0e3ce14 | Achado | Sev |
|---|---|---|---|
| 1 | `browse-cdp/src/browser.rs:351` | fila do writer WS **unbounded** | P0 |
| 2 | `browser.rs:352` (8192), `:737` (4096), `lib.rs:665` (2048) | `broadcast` de eventos com `params: Value` | P0 |
| 3 | `browser.rs:345` | `max_message_size(512 MiB)` (+ frame size) | P1 |
| 4 | `screencast.rs:23` | frames em `mpsc` **unbounded** | P0 |
| 5 | `screencast.rs:41` | `tokio::spawn` por frame só para o ack | P1 |
| 6 | `screencast.rs:93` | `base64::decode` inline na worker | P0 |
| 7 | `network.rs:462`, `console.rs:76` | eventos em `mpsc` **unbounded** | P1 |
| 8 | `browse-script/src/host.rs:115` | engine→host **unbounded** (defesa anti-deadlock do thread JS; sem cap) | P1 |
| 9 | `browse-relay/src/handshake.rs:340`, `link.rs:434` | saída WS do relay **unbounded** | P1 |
| 10 | `rowse-stream/protocol.rs` (branch separada) | `encode_frame` copia o JPEG inteiro num `Vec` novo | P1 |
| 11 | `rowse-stream/server.rs` (branch separada) | `try_send` dropa frame **sem contador** | P1 |
| 12 | `browse-page/src/hitl.rs:363` | `base64::encode` do frame na worker Tokio | P0 |
| 13 | `browse-relay/src/rowse.rs` cache AX global `Mutex` | lock curto ok hoje; sem cap por aba | P2 |
| 14 | `browser.rs` `pending: Mutex<HashMap<i64, oneshot>>` | lock curto ok; `send` abandonado limpa por timeout | P2 |

### 3.4 Recomendação de canais por borda **[P]**

| Borda | Hoje @0e3ce14 | Recomendado | Política |
|---|---|---|---|
| Eventos CDP de controle | `broadcast(8192/4096/2048)` | `broadcast(1024)` ou `mpsc` por consumidor com contador de `Lagged` | estado → `watch`; progresso → drop-oldest com métrica |
| Frames de screencast (humano) | `mpsc` unbounded | `watch` latest-only (ou `mpsc(2)` + drop) | nunca bloquear o reader CDP |
| Frames de screencast (gravação) | `sync_channel(30)` | manter | `try_send` + contadores (já existe) |
| Writer WS do CDP | `mpsc` unbounded | `mpsc(64)` | `send().await` para comando; `try_send` para ack/telemetria; timeout |
| Saída para o cliente (human stream) | `mpsc(32)` (rowse-stream) | manter 32, separar controle de frame | frame: `try_send`; controle: reserva ou fila própria |
| Input de pointer | `mpsc(8)` + `MoveSlot` | manter | move coalescido; down/up ordenados |
| Ack de frames | `AckWindow(8)` consultivo | manter, documentar: auditoria/latência, não crédito | crédito real só se teste de caos exigir |
| Engine→host (QuickJS) | unbounded | manter com cap de bytes/logs | unbounded é defesa contra deadlock; limitar conteúdo |
| Extensão→relay por aba | `broadcast(256)` | manter | bound já justificado em `tabs.rs` |

### 3.5 Pipeline recomendado **[P]**

```text
CDP screencast ──► [decode base64 em spawn_blocking] ──► FrameHub watch (latest-only)
                                                        │
cliente WS ◄── writer (mpsc 32; frame try_send/drop, controle reserve) ◄── forwarder (ack window)
   │ ack seq
   ▼
AckWindow (AtomicU64 no lugar de Mutex, se hot) ──► métricas dropped/latency

input WS ──► parser ──► pointer mpsc(8) ──► pump (MoveSlot latest) ──► CDP Input.dispatch*
                    └─► key/text/ime ordenados ──────────────────────► CDP Input.dispatch*

CPU pesado: spawn_blocking ──► (opcional) pool Rayon dedicado
```

### 3.6 Fronteiras de `spawn_blocking`

- **Já coberto [C]**: imagem em `raster.rs`; arquivo, ffmpeg, PDF e HAR em
  `browse-capture`; host lookup e resolver HTTP em `browse-relay`; QuickJS em threads
  dedicadas com slice de CPU e interrupt.
- **Adicionar [P]**: base64 do screencast e do HITL acima de ~64 KiB; cifra/hash de
  imprint > 1 MiB; qualquer `fsync`. **Nunca**: `block_in_place`, `rayon` direto na
  worker ou `std::fs` sem `spawn_blocking`.
- O blocking pool do Tokio tem default alto (centenas de threads) **[E]**; para
  CPU-bound sustentado, pool Rayon dedicado evita saturá-lo **[P]**.

### 3.7 `select!`, cancelamento e timeouts **[E]**

Só branch cancel-safe em `select!`: `mpsc::recv`, `broadcast::recv`, `watch::changed`,
`JoinSet::join_next`, `StreamExt::next`, `AsyncReadExt::read`, `AsyncWriteExt::write`.
`read_exact`, `write_all`, `Mutex::lock`, `Semaphore::acquire` e `Notify::notified`
**não** são (tokio docs; cruzado com `rust-research-report.md` §2.3).
`biased;` só com prioridade real (shutdown/cancel). Timeout por
`timeout_at(deadline, fut)`, nunca corrida `sleep` + precondition. Toda task tem dono
e é abortada no drop; `JoinSet` para grupos; `AbortHandle` para forwarders. Ao
cancelar operação de página, `Page.stopLoading` + estado consistente antes de liberar
o Raptor **[P]**.

### 3.8 Pitfalls a proibir em review

`Arc<Mutex<T>>` como registry global; lock atravessando await; `unbounded_channel` de
evento de browser; `tokio::spawn` por frame; `select!` com branch não cancel-safe;
timeout com precondition racy; retry infinito em 407/429; `sleep` para coordenar em
vez de `Notify`/`watch`/`Barrier`.

## 4. Paralelismo CPU-bound

### 4.1 Onde ajuda × onde não **[P]**

| Candidato | Carga | Ordem importa? | Veredito |
|---|---|---|---|
| JPEG crop/encode, PNG decode/stitch, image diff | média/alta por frame | por frame, não entre frames | **sim**: `par_chunks` de scanlines/tiles dentro do `spawn_blocking` existente |
| Hash/sha256, ChaCha20 do imprint | alta em MBs | não | **sim** se > 1 MiB; hoje cabe em `spawn_blocking` |
| Poda/serialização AX, token estimate, corpus | média | preservar ordem da árvore | **talvez**: medir 5k nós antes |
| Tokenizer/corpus de benchmark | alta em lote | não | **sim** em ferramenta de teste |
| Clone soak / cripto em lote de testes | alta | não | **sim** em testes pesados |
| Dispatch CDP, input, frame send/ack | baixa por item, I/O | **sim** | **não**: ordem e latência mandam |
| QuickJS | CPU com estado | sim | **não**: já tem thread própria + interrupt por slice |

### 4.2 Granularidade **[E/P]**

Job pequeno demais domina em overhead: agrupar com `par_chunks`/`par_chunks_mut` em
vez de `par_iter` por elemento **[E]** (Dantalion). Chunk alinhado a L1/L2 e acesso
contíguo: para `[u8]` de imagem, chunks por fileira de tiles; para `[u64]`, ~L2/
`size_of::<u64>()` **[E]**. Threshold prático: só paralelizar quando a função
sequencial passar de ~100 µs–1 ms por item e houver ≥ 4 itens **[P]** (estimativa a
medir). Desbalanceamento: ordenar por peso antes de `par_iter` ou usar `join`
recursivo **[E]**.

### 4.3 Rayon × `spawn_blocking` **[P]**

De `async`: `tokio::task::spawn_blocking(move || pool.install(|| par_work())).await`;
nunca `par_iter` direto na worker. Pool dedicado `ThreadPoolBuilder` (não competir com
I/O do Tokio nem com o blocking pool); tamanho = núcleos físicos para imagem/hash.
Um `Semaphore` de jobs CPU limita fila e memória; o `PackLimits` atual limita
Raptor/contexto/CDP, **não** CPU — adicionar `max_cpu_jobs` se Rayon entrar.
Integração: executor de percepção recebe `Arc<CpuPool>` e um `MemoryReservation`;
o ator do Raptor não espera CPU sem timeout/cancelamento.

### 4.4 `crossbeam`/`flume` quando valem **[P]**

- `crossbeam-channel`: writer thread bloqueante (gravação MJPEG) que precise de MPMC
  ou `select!` síncrono; hoje `std::sync::mpsc::sync_channel(30)` basta **[C]**.
- `flume`: ponte async+sync no mesmo canal; só quando essa mistura aparecer.
- `crossbeam::queue::ArrayQueue`: buffer MPMC fixo sem async; reuso de buffers, não
  evento de browser.

### 4.5 Medição sugerida (criterion, `benches/`) — gate para adotar **[P]**

| Bench | Entrada | Métrica | Critério para adotar Rayon |
|---|---|---|---|
| `base64_decode` | 15 KB e 100 KB | ns/op, aloc | ganho > 1,3× mediana, sem p95 pior |
| `jpeg_crop_encode` | 320×120 e 1280×720 | ms/op | > 1,3× |
| `ax_prune` | 5k nós | ms/op | > 1,3× |
| `imprint_encrypt` | 1 MB e 8 MB | ms/op | > 1,3× |
| `frame_encode` | 100 KB × 1000 | aloc/bytes | menos 1 cópia |

## 5. Memória e zero-copy

### 5.1 Estado **[C]**

| Dado | Representação | Comentário |
|---|---|---|
| Frame de screencast | `Arc<Vec<u8>>` | clone O(1), imutável: bom |
| Frames da gravação | `Arc<Vec<u8>>` + `sync_channel(30)` | bounded + contadores: bom |
| Evento CDP | `serde_json::Value` clonado por broadcast | multiplica memória por subscriber |
| Frame para o cliente | `Vec<u8>` novo (header+jpeg copiado) no `rowse-stream` | 1 cópia por frame |
| AX | `String`/`Value` por nó, cache por aba | sem `MAX_AX_BYTES` por aba |
| Imprint | envelope base64 variável | caps 8 MiB/10k entradas existem |
| QuickJS | heap próprio, limite 64 MiB, stack 1 MiB | bom |
| Corpo HTTP do relay | `bytes::Bytes` | `bytes` já é dep do relay |

### 5.2 Baixo risco (P0/P1) **[P]**

1. Manter `Arc<Vec<u8>>` para JPEG imutável; `Bytes` só onde há fatiamento sem cópia.
2. Capar o `broadcast` e contar `Lagged`; **contador de drops** no `try_send` do stream.
3. Evitar `Vec` intermediário: `base64::encode_slice`/`decode_slice` em buffer
   pré-alocado; `serde_json::to_vec` direto no buffer final.
4. **`BytesMut` com prefixo reservado**: decodificar o JPEG depois de `4 + header_len`,
   preencher header in place e congelar `Bytes` (elimina a cópia do `encode_frame`).
   `Cow<'a, T>` só em parsers/config, não no frame path.

### 5.3 Médio prazo **[P]**

- `CdpEvent.params` como `Bytes` (JSON bruto) ou separar eventos pequenos (controle)
  de grandes (frame/network body); `Bytes` torna o fan-out O(1) de payload.
- Pool de buffers reutilizáveis (`Vec<u8>`/`BytesMut`) por sessão com cap e devolução no drop.
- `MemoryPool` com reserva RAII por Hunt/Raptor (modelo DataFusion, `rust-research-report.md`
  §2.5), integrado ao `PackLimits`.
- `MAX_AX_BYTES`/`MAX_AX_NODES` por snapshot e por aba.

### 5.4 Caps e quotas (revisão) **[C/P]**

| Cap | Valor hoje | Avaliação |
|---|---|---|
| `broadcast` CDP / driver | 8192, 4096 / 2048 | **alto demais** se carregar frame; reduzir ou separar por tipo |
| Saída do stream / `ACK_WINDOW` / gravação | 32 / 8 / 30 | ok (ack é consultivo) |
| `MAX_IMPRINT_BYTES`/entradas | 8 MiB / 10k | ok; validar com corpus real |
| `max_tokens` AX | 20k (arg) | falta cap de bytes independente |
| QuickJS / corpo HTTP / `EVENT_BUFFER` | 64 MiB / 16 MiB / 256 | ok |
| Mensagem WS CDP | 512 MiB | **reduzir** ao necessário (screenshot máximo real) |

### 5.5 Soak e profiling **[P]**

Baseline RSS por Raptor com N=1,8,32 contextos; slope em soak de 1 h, fds
(`/proc/self/fd`), tasks (`JoinSet` vazio), zumbis e `Target.getTargets` no baseline.
`dhat`/`heaptrack` em teste de feature, stats do alocador em produção, contadores de
bytes por canal. Aceite proposto: RSS flat ±5% no soak, zero unbounded crescendo,
`dropped` observável.

### 5.6 WASM/JS/QuickJS **[C/P]**

QuickJS já tem limite de heap/stack e interrupt por slice **[C]**: buffers de imagem
não entram no heap JS (dobraria memória e furaria o limite). WASM não existe hoje; se
entrar, linear memory com cap explícito e orçamento separado **[P]**.

## 6. Checklist de auditoria/aplicação (P0/P1/P2) **[P]**

| ID | Item | Evidência | Aceite |
|---|---|---|---|
| P0-1 | Bounded WS writer no CDP | `browser.rs` writer | teste com writer lento: RSS flat, comando com timeout |
| P0-2 | Screencast bounded/latest-only + ack sem spawn por frame | `screencast.rs` | 2 min de animação sem consumidor: RSS flat, `dropped>0` |
| P0-3 | Base64/JPEG do screencast e HITL em `spawn_blocking` | `screencast.rs`, `hitl.rs` | latência p95 de comando CDP sem regressão |
| P0-4 | Reduzir `broadcast`/`max_message_size` e contar `Lagged` | `browser.rs`, `lib.rs` | pior caso por tipo de evento documentado |
| P0-5 | Contadores de drop no stream + ack documentado | `rowse-stream` (branch separada) | `dropped/coalesced` no evento de status |
| P0-6 | Auditar unbounded restantes (`network`, `console`, `script host`, `link`) | §3.3 #7–9 | cada canal: bound + política ou razão documentada |
| P1-1 | `bytes::Bytes`/`BytesMut` no frame path | `rowse-stream/protocol.rs` | bench `frame_encode`: menos 1 cópia |
| P1-2 | Lints restantes + MSRV (+ toolchain revisitada) | §2.3 | `cargo fmt --check`, `clippy -D warnings` verdes por onda |
| P1-3 | `#[non_exhaustive]` + `# Errors` + `expect` policy | §2.3 | `cargo doc` sem warning; grep de `unwrap` de produção cai |
| P1-4 | Pool Rayon dedicado para imagem (se bench aprovar) | §4.5 | ≥1,3× mediana, sem p95 pior |
| P1-5 | Caps AX por aba/snapshot (`MAX_AX_BYTES`) | `rowse.rs` AX | erro tipado ao estourar |
| P1-6 | Pool de memória RAII por Hunt/Raptor | §5.3 | reserva libera no drop; teste de estouro |
| P2-1 | `crossbeam`/`flume` só com necessidade MPMC/ponte | §4.4 | ADR com caso concreto |
| P2-2 | Reconexão com ticket rotativo + métricas por lease | stream ADR-3 | teste de caos: nenhum frame duplicado |
| P2-3 | `loom`/`proptest` da máquina de estados do stream | `rowse-stream/src/state.rs` | modelo sem deadlock |
| P2-4 | Baselines criterion no CI | §4.5 | trend por PR |

**Já está bom (não inflar)**: ator por Raptor com fila limitada e `watch`; semáforos
RAII do Pack; gravação bounded com contadores; `spawn_blocking` de imagem;
`Arc<Vec<u8>>` para JPEG; caps do imprint e do QuickJS; `panic = "abort"` +
per-package `opt-level` para deps quentes; ausência de `unsafe` nos crates novos.

## 7. Consolidação com as outras pesquisas

Proposta original da pesquisa era uma nota única de arquitetura Rust; esta consolidação
a realiza em quatro arquivos sem editar os existentes:

```text
docs/rowser/RUST-ENGINES.md ........... engines/FFI/headless (esta nota irmã)
docs/rowser/RUST-STYLE-STREAMING.md ... este arquivo: style, canais, CPU, memória
docs/rowser/RESEARCH-SYNTHESIS.md ..... cruzamento das 4 pesquisas + ADRs + status real
docs/rowser/RESEARCH-ACTIONS.md ....... backlog acionável (IDs RA-*)
```

ADRs curtas propostas na pesquisa de style/streaming (status `proposed` até o
operador/orquestrador aceitá-las; ver `RESEARCH-SYNTHESIS.md` para o estado):

- **ADR-7 — Política de canais**: borda de browser-event limitada; `watch` estado,
  `broadcast` só fan-out pequeno, `mpsc` comandos; drop policy + contador obrigatórios.
- **ADR-8 — Representação de payload**: `Arc<Vec<u8>>` para frame imutável; `Bytes`
  onde há fatiamento; `Value` só para evento pequeno.
- **ADR-9 — Fronteira CPU**: `spawn_blocking` sempre; Rayon só com bench ≥1,3× e pool dedicado.
- **ADR-10 — Toolchain e lints**: MSRV declarado, rustfmt único, lints de workspace por onda.
- **ADR-11 — Memória como recurso**: reservas RAII por Hunt/Raptor + caps por estrutura.
- **ADR-12 — Ack/backpressure do stream**: ack é auditoria/latência; crédito real só
  se o teste de caos exigir.

Cruzamento: `rust-research-report.md` fornece toolchain/lints, atores/cancelamento e
pool de memória; `rust-engines-research.md` decide engine e FFI; `stream-research.md`
fixa transporte e estados do HumanControl. Esta nota adiciona a camada mecânica
(canais, CPU, buffers).

## 8. Fontes

Acesso a todas em **2026-12-15**. [E] externa · [C] código local.

| Fonte | URL / path | Uso |
|---|---|---|
| Rust Style Guide | https://doc.rust-lang.org/style-guide/ | formatação/doc [E] |
| Rust API Guidelines + checklist | https://rust-lang.github.io/api-guidelines/ · /checklist.html | C-* [E] |
| Google Rust Style Guide | https://google.github.io/styleguide/rustguide.html | naming/borrow/expect [E] |
| Tokio Streams | https://tokio.rs/tokio/tutorial/streams | Stream/adapters/pin [E] |
| OneUptime Tokio runtime | https://oneuptime.com/blog/post/2026-02-01-rust-tokio-async-runtime/view | artigo prático, não oficial [E] |
| Biriukov Tokio I/O | https://biriukov.dev/docs/async-rust-tokio-io/1-async-rust-with-tokio-io-streams-backpressure-concurrency-and-ergonomics/ | backpressure/cancelamento [E] |
| Rayon / crossbeam / flume / bytes | https://docs.rs/rayon/ · https://docs.rs/crossbeam/ · https://docs.rs/flume/ · https://docs.rs/bytes/ | versões/MSRV a conferir [E] |
| Dantalion concurrency | https://dantalion.nl/2026/10/08/rust-concurrency-and-parallelism.html | chunking/cache [E] |
| tokio-tungstenite / hyper | https://docs.rs/tokio-tungstenite/ · https://docs.rs/hyper/ | cancel safety [E] |
| Rust Blog releases | https://blog.rust-lang.org/ | 1.100.1 (2026-11-27), 1.99.x [E] |
| Rust 1.85/2024 | https://blog.rust-lang.org/2025/02/20/Rust-1.85.0/ | edition 2024 desde 1.85 [E] |
| Código Rowser | `rust/crates/*` @ `0e3ce14` (linhas atuais na §1.3/§3.3) | [C] |
| Docs Rowser | `docs/rowser/{ARCHITECTURE,SECURITY,INTEGRATION,ROADMAP,RUST-ENGINES}.md` | contrato local [C] |
| Notas irmãs | `rust-research-report.md`, `rust-engines-research.md`, `stream-research.md` | cruzamento [C] |

Limitações: sem `rustc`/`cargo` nesta lane de consolidação, nada foi compilado,
medido ou benchmarkado; capacidades e ganhos são **[P]** a validar com criterion e
soak. MSRV das crates do ecossistema não foi checado individualmente; contagem de
`unwrap` inclui testes.
