# Rowser — performance extrema, layout de memória e baixo nível em Rust

> **Consolidação `research2-docs` (2026-12-15).** Cópia/adaptação integral da nota da research lane `rust-perf-lowlevel-research` (`rust-perf-lowlevel-research.md`, 343 linhas úteis + report irmão), preservando fontes/URLs/datas, tabelas, marcadores `[E]/[C]/[P]`, achados do código @ `6610597`, recomendações PF-P0/P1/P2, não-fazer e riscos/limitações. Backlog executável: [`RESEARCH-ACTIONS.md`](RESEARCH-ACTIONS.md) §6 (IDs `PF-*`); síntese: [`RESEARCH-SYNTHESIS.md`](RESEARCH-SYNTHESIS.md) §1A. Nenhum bench novo foi rodado nesta consolidação; nenhum item PF-* está aplicado.

> Lane de research `rust-perf-lowlevel-research`, 2026-12-15. Somente pesquisa/documentação:
> nenhum repo, vault, código, browser vivo, relay, OpenBao ou painel foi tocado; nenhum browser MCP
> foi usado. Código lido: worktree `/tmp/opencode/rowser-integration` @ `6610597` (linhas podem
> divergir de docs escritos em SHAs anteriores). Docs lidos: `PHASE-HANDOFF.md`,
> `ADDENDUM-browser-x-brand.md` §7/7.1/7.2, `stream-research.md`, `rust-research-report.md`,
> `rust-style-streaming-research.md`, `rust-engines-research.md` e
> `docs/rowser/{ARCHITECTURE,RUST-STYLE-STREAMING,RUST-ENGINES,RESEARCH-SYNTHESIS,RESEARCH-ACTIONS,INTEGRATION,HUMAN-CONTROL}.md`.
> Fontes públicas acessadas em **2026-12-15** (tabela na §9). Marcadores: **[E]** evidência/medição
> de fonte externa lida · **[C]** código/doc local do Rowser lido · **[P]** proposta/estimativa
> desta nota (não é fato nem medição). Nenhum benchmark novo foi rodado nesta lane.

## 1. Sumário executivo e critérios

1. **O gargalo medido não é o Rust: é o Chrome e o compositor.** Captura por `captureScreenshot`
   tem piso de ~46 ms (p50 46,35 ms; p95 52,97 ms para 320×120) e round-trip de
   `Input.dispatchMouseEvent` p50 16,64 ms/p95 18,48 ms em loopback **[E: stream-research §1.2]**.
   O HumanControl E2E mediu p95 input→paint de 54–71 ms contra gate de 250 ms **[C:
   HUMAN-CONTROL.md §12]**. Otimização de nanossegundos em JSON não move esse p99; fila,
   coalescência, alocador e captura movem.
2. **O build de release já está no lado "rápido" do perf book**: `lto = true` (fat),
   `codegen-units = 1`, `panic = "abort"`, `strip = true` (`rust/Cargo.toml:44-49`) **[C]**, que são
   exatamente as alavancas de velocidade recomendadas **[E: perf-book/build-configuration]**.
   Mas os crates do workspace compilam com `opt-level = "z"`, e só deps quentes têm `3`
   (`Cargo.toml:50-78`) **[C]**; o próprio perf book diz que `"z"` "may also reduce runtime speed"
   **[E]**. Isso é um experimento barato, não uma certeza.
3. **O caminho de frame tem uma cadeia de cópias conhecida e mensurável** [C]:
   `Message::Text → text.to_string()` (`browse-cdp/src/browser.rs:425-432`) →
   `serde_json::Value` (aloca a string base64) → `params.cloned()` (`browser.rs:452-457`) →
   base64 decode → `encode_frame` copiando o JPEG inteiro (`rowser-stream/src/protocol.rs:108-115`).
   Duas a quatro cópias do payload por frame são removíveis sem `unsafe`.
4. **`broadcast` de `CdpEvent { params: Value }` clona o payload por subscriber** **[C:
   browser.rs:444-463 + tokio broadcast semantics]**; com screencast, network, console e o pump da
   aba, um frame grande é copiado várias vezes antes de qualquer decode. `Arc<Value>`/`Bytes` é o
   corte de fan-out O(1).
5. **`Arc<Vec<u8>>` para JPEG imutável é a escolha certa e já é usada** (`ScreencastFrame.jpeg`,
   `rowse_stream::FrameData`, recording) **[C: driver.rs:872-873, server.rs:49-58]**; `bytes` só
   existe no relay para corpos HTTP (`serve.rs:14`) **[C]**. Não trocar por inércia: `Bytes` ganha
   onde há fatiamento.
6. **`std::simd` continua nightly em 2026**: a std 1.100.1 (2026-11-25) ainda marca
   `portable_simd` como experimental (issue #86656) **[E]**; no pin 1.99.1 do repo **[C]** também
   não está estável. SIMD em stable = `std::arch` com unsafe ou crates existentes.
7. **`base64`, `png` e `sha2` já fazem SIMD quando disponível**: base64 tem engines `Simd`
   (AVX2/NEON com detecção em runtime; docs.rs documenta 0.23.1, o workspace usa 0.22.1) **[E:
   docs.rs/base64][C: Cargo.lock:66-74]**, o profile já dá `opt-level = 3` a
   `png/fdeflate/simd-adler32/crc32fast/base64/serde_json` **[C]**, e `sha2` usa SHA-NI/aarch64-sha2
   **[E: docs.rs/sha2]**. SIMD custom nesses pontos é desperdício até um perfil provar o contrário.
8. **io_uring não é caminho agora**: os syscalls `io_uring_*` são bloqueados pelo seccomp default
   de Docker e do `RuntimeDefault` do containerd/Kubernetes **[E: docs.docker.com/engine/security/seccomp]**,
   e `tokio-uring` (0.5.0, 2024-05), `monoio` (0.2.4, 2024-08) e `glommio` (0.9.0, 2024-03) estão
   parados há ~2–3 anos **[E: crates.io]**. O relay é dominado por WS/CDP/PTY, não por IOPS de disco.
9. **O maior consumo de memória é o Chrome, não o Rust**: cada Raptor é um processo Chromium
   próprio **[C: ARCHITECTURE.md §1]**. O alocador global do relay muda latência/tail do processo
   Rust, não o RSS dos Raptors; medir os dois separadamente.
10. **Regra da frente: medir antes de trocar.** Nenhuma mudança de alocador, `unsafe`, SIMD, arena,
    shm ou io_uring entra sem bench antes/depois e aceite numérico (banca na §7). O que não passar
    fecha como "não fazer" com a tabela anexada.

### 1.1 Critérios de decisão

| Critério | O que exige | Peso |
|---|---|---|
| p99/tail latency | melhora de p99 no alvo (frame/input/CDP/AX) **sem** piorar p95; histograma com N e IC, não média | gate |
| Zero-copy real | cópia(s) eliminada(s) comprovada(s) por contagem de bytes/alocações (dhat), não por estética | gate |
| Footprint | RSS e fds flat no soak (±5% proposto); nenhum unbounded; caps justificados por pior caso | gate |
| Segurança/unsafe | `unsafe` novo só com `# Safety`/`// SAFETY:`, Miri/fuzz onde puro, e motivo esgotado (sem alternativa segura) | gate |
| Portabilidade | compila em x86_64 e aarch64 Linux; detecção em runtime; fallback escalar | gate |
| Manutenção/supply | crate ativa, licença compatível (MIT/Apache/BSD), 1 maintainer ok se auditável; sem dep nova por entusiasmo | desempate |
| Esforço | S/M/L; S só entra agora se o ganho for medido ou trivialmente removível | desempate |

## 2. Metodologia de profiling e benchmark

### 2.1 O que medir, por superfície

| Superfície | Métrica primária | Instrumentação | Cuidado |
|---|---|---|---|
| Frame de screencast | sojourn por estágio: Chrome→broadcast→slot→forwarder→fila WS→write→ack do cliente | `Instant` monotônico por estágio + histograma; `StreamStats` já conta produced/delivered/coalesced/dropped **[C]** | medir desde a chegada do evento (t0), não desde o início do processamento (coordinated omission) **[E: Gil Tene, "How NOT to Measure Latency"]** |
| Input HumanControl | texto WS→map→pump→`Input.dispatch*`→reply CDP→(paint) | timestamps por etapa; N≥1000 moves para p99 | p95 do E2E já é 54–71 ms **[C]**; p99 precisa de amostra maior |
| Comando CDP | `send()`→`oneshot` reply por método | wrapper no `Cdp::send` com histograma por método | incluir `captureScreenshot` separado: piso de compositor domina **[E]** |
| AX snapshot | início→fim; nós brutos/mantidos; bytes; tokens estimados | `ax_snapshot` stats atual **[C: rowse.rs:681-730]** | comparar mesma página/fixture; AXTree do Chrome é dinâmico |
| Memória | RSS (`/proc/self/status` VmRSS, `smaps_rollup`), pico, fds (`/proc/self/fd`), threads (`/proc/self/task`) | polling 100 ms no soak; por processo Chrome via cgroup `memory.current` | Rust vs Chrome separados |
| CPU throttling | `cpu.stat` do cgroup v2: `nr_throttled`, `throttled_usec` **[E: docs.kernel.org/admin-guide/cgroup-v2.html]** | ler antes/depois de cada run | container 8 CPU com quota de 100 ms pode criar p99 de dezenas de ms |

### 2.2 Ferramentas (estado 2026)

- **criterion 0.8.2** (2026-02-04) **[E: crates.io]**: bom para micro comparação com regressão;
  mede **lotes** e reporta mean/median/stddev/MAD com IC bootstrap, **não p99** **[E: criterion
  book, Analysis Process]**. Usar para `encode_frame`, base64 decode, `ax_prune`, sha256.
- **divan 0.1.21** (2025-04-10) e **iai-callgrind 0.16.2** (2026-12-04) **[E: crates.io]**: iai
  mede instruções/cycles via Valgrind, baixa variância, ideal para CI e para máquina ruidosa.
- **hdrhistogram 7.6.0** (2026-07-18) **[E: crates.io]**: histograma de alta faixa para p99/p999;
  alternativa sem dep é um histograma logarítmico próprio de buckets fixos.
- **dhat-rs 0.3.3**: profiling de alocações in-process (bytes e blocos por site) **[E:
  perf-book/heap-allocations recomenda DHAT]**. `heaptrack`/Valgrind exigem LD_PRELOAD/execução
  externa.
- **perf**: `perf_event_open` é bloqueado no seccomp default do Docker **[E: Docker seccomp docs]**;
  rodar no host ou com perfil que permita `perf_event_open`/`CAP_PERFMON`, nunca depender dele
  dentro do container.
- **pprof 0.15.0 / flamegraph 0.6.15** **[E: crates.io]** para amostragem em Rust; alternativa
  `tracing` spans + tokio-console para async.

### 2.3 Regras de medição (anti "benchmark theater")

1. **Release sempre** (`--release`); debug só para lógica. Perf book: speedups de 10–100× são comuns entre dev e release **[E]**.
2. **Mesma máquina, mesmo binário, mesma fixture**; nunca comparar número de outra lane ou de outro host.
3. **Pinar CPU** (`taskset -c` ou cgroup cpuset) e rodar com o container quieto; registrar `cpu.stat`.
4. **Warmup** antes de medir (criterion já faz **[E]**); aquecer caches de código e alocador.
5. **Distribuição, não média**: reportar p50/p95/p99/p999, N, min, max e outliers; média sozinha é proibida para decisão.
6. **N suficiente**: p99 precisa de ≥100 amostras no bucket e idealmente ≥1.000 eventos; <100 é anedota.
7. **Evitar benchmark de 1 frame**: micro ok para função pura; para o pipeline, rodar ≥30 s/≥1.000 frames.
8. **Frames reais sintéticos distintos**: fixture animada é o pior caso de banda; página de texto é o melhor; reportar as duas **[E: stream-research §1.2]**.
9. **Medir alocação junto**: tempo sem alocação esconde o custo do malloc no p99.
10. **Sem otimizar caminho <5% do total**: anexar o perfil que mostra a fração antes de qualquer troca.

## 3. Alocação e layout

### 3.1 Alocador global no contexto multi-processo/multi-thread

- Hoje: alocador do sistema (glibc malloc no Linux) via std, sem `#[global_allocator]` no workspace **[C: grep vazio em `rust/crates`]**.
- Candidatos **[E: crates.io, 2026-12-15]**: `mimalloc 0.1.52` (MIT, 2026-05-22), `tikv-jemallocator 0.8.0` (MIT/Apache-2.0, 2026-12-06), `jemallocator 0.5.4` (2023-07-27, parado). O perf book documenta os dois primeiros **[E]**.
- **O que o alocador global NÃO resolve**: cada Raptor é um processo Chromium separado com o alocador próprio do Chrome **[C: ARCHITECTURE.md §1]**. Trocar o alocador do relay não reduz o RSS do Chrome; afeta só o processo Rust (relay, stream, vault, pack) e as threads QuickJS.
- **Onde pode ajudar**: o relay aloca muito por evento CDP (árvore `serde_json::Value` + `String` por campo) e tem múltiplas tasks em 8 CPUs; allocators com tcache/free-list por thread reduzem contenção de arena e jitter de p99. jemalloc também tem purga/THP configuráveis, o que pode **aumentar** RSS se mal configurado **[E: perf-book/build-configuration]**.
- **Aceite [P]**: p99 de input/frame −10% ou RSS −10% com throughput igual; senão manter glibc. Testar mimalloc primeiro (MIT, drop-in, cross-platform) e só depois jemalloc (mais knobs, binário maior).
- **Atenção**: `panic = "abort"` (`Cargo.toml:49`) **[C]**: falha de alocação/abort não vira `JoinError`; caps de memória continuam sendo a defesa.

### 3.2 Arenas (bumpalo)

`bumpalo 3.20.4` (MIT/Apache-2.0) é bump allocation para alocação em fase, sem `Drop` individual; a API `Allocator` no std é nightly, mas há `allocator-api2` para collections compatíveis em stable **[E: docs.rs/bumpalo]**.

- **Encaixe real no Rowser**: o parse de um snapshot AX produz uma árvore `Value` transitória + Strings de role/name/state. Uma arena por snapshot cortaria milhares de frees, mas `serde_json` não aceita alocador custom em stable **[E: bumpalo docs + allocator_api nightly]**, e os `AxNode` precisam sobreviver ao parse (cache por aba) **[C: rowse.rs:883-912]**. Ou seja: arena é um mau encaixe para o AX cache; só faria sentido se o parse fosse totalmente transitório (ex.: token estimate, filtro `find`).
- **Onde cabe sem forçar**: buffers por frame/parse com posse de curto prazo (ex.: montar a lista de pontos de um drag, adjacência de `ax_depths`), ou ferramentas de teste. Medir antes.
- **Custo/portabilidade**: bumpalo é `!Sync` (precisa de um Bump por thread/`bumpalo-herd`) **[E: docs.rs/bumpalo]**; adiciona uma dep e um modelo de lifetime novo. P2, só com bench.

### 3.3 SmallVec/ArrayVec/CompactString

`smallvec 1.16.6` estável (2.0.0-rc.2), `arrayvec 0.7.9`, `compact_str 0.10.0` **[E: crates.io]**. O lockfile do Rowser já traz `smallvec 1.16.5` transitivamente **[C: rust/Cargo.lock:1767-1768]**, então adotá-lo pode não adicionar crate novo. O perf book avisa: `SmallVec` reduz alocações mas é levemente mais lento nas operações normais (checa heap vs inline) e pode aumentar o tipo; bench obrigatório **[E]**.

Hotspots candidatos **[C]**:

| Local | Hoje | Proposta | Ganho hipotético |
|---|---|---|---|
| `rowse.rs:549-565` `ax_state` | `Vec<String>` com `name.to_string()` de flags estáticas | `SmallVec<[&'static str; 4]>` (as flags são `&'static str`) | zero alloc por nó com estado |
| `rowse.rs:545-547` `ax_text` | `String` por campo | `&str` emprestado do `Value` + truncar só na saída | menos cópias no parse |
| `coords.rs:81-96` `interpolate_points` | `Vec<(f64,f64)>` por flush | `SmallVec<[(f64,f64); 16]>` ou buffer reutilizado | 1 alloc por flush de drag |
| `rowser-stream/server.rs:824-832` `points` | `Vec<TouchPoint>` | `SmallVec<[TouchPoint; 2]>` | 1 alloc por evento touch |
| `browse-cdp/lib.rs:232` `tree_ids` | `HashSet<String>` | `HashSet<u64>`/FxHash se ids numéricos | hash mais barato |

### 3.4 SoA/AoS, cache lines, MaybeUninit

- **SoA vs AoS** **[P]**: o AX chega como AoS de `Value` e é percorrido 3× (`ax_depths`, `ax_value_text_nodes`, filtro). Um estágio SoA (arrays de índice, role `&str`, name range, flags) num único `Vec` melhoraria localidade e evitaria `Vec` por nó em `children()` (`rowse.rs:585-591`). O tamanho é modesto (5k nós); medir `ax_prune` antes.
- **Cache lines/false sharing** **[E: Nomicon/other-reprs `repr(align)`]**: `StreamStats` tem 21 `AtomicU64` (~168 B, 3 linhas) atualizados por tasks diferentes; `#[repr(align(64))]`/padding por produtor é possível, mas cada update é ~ns contra 16–46 ms de CDP/captura **[E/C]**. **Não justificado hoje**; só medir com `perf c2c` (no host).
- **MaybeUninit** **[E: Nomicon/uninitialized]**: útil para reutilizar capacidade sem zerar (ex.: ler em `spare_capacity_mut`). O caminho de frame atual usa `Vec::with_capacity` + `extend_from_slice` **[C: protocol.rs:110-114]**, que já escreve sem zerar. Não introduzir `unsafe`/MaybeUninit sem um bench mostrando o zeroing como custo.
- **Tipos grandes**: `AxNode` carrega `bounds: Option<Value>` (mapa heap) **[C: rowse.rs:527-535]**; um `Rect { x, y, w, h }` de 32 B evitaria um mapa por nó e é serializável no fim. `FrameHeader.kind: String = "frame"` aloca por frame **[C: protocol.rs:91-106]**; enum unitário `FrameKind` resolve sem heap.

### 3.5 Hashers e serde_json

- `FxHash` (`rustc-hash 2.1.4`) é ótimo para chaves curtas/inteiras; `AHash` (`ahash 0.8.17`) usa AES quando disponível **[E: perf-book/hashing]**. Regra: FxHash só para chaves internas confiáveis (ids numéricos, índices); manter hasher de qualidade em mapas indexados por conteúdo de página (HashDoS).
- Mapas quentes hoje são pequenos e de controle: `Pending` por id i64 (`browser.rs:353`), índice de nós AX (`rowse.rs:578,617`), caches de ref AX (`rowse.rs:883-895`) **[C]**. Trocar por FxHash é P3 até o perfil mostrar hash no top.
- `serde_json 1.0.157` **[E]** já tem `opt-level = 3` no profile **[C]**. Para eventos de controle (`Value`) é aceitável; para payload grande de frame, o custo é parsear/copiar a string base64 (§4).

### 3.6 LTO/codegen-units e o `opt-level`

`[profile.release]` do workspace: `opt-level="z"`, `lto=true`, `codegen-units=1`, `strip=true`, `panic="abort"`; `png/fdeflate/miniz_oxide/flate2/simd-adler32/crc32fast/serde_json/base64/rquickjs-sys` em `opt-level=3` **[C: Cargo.toml:44-78]**.

- LTO fat + codegen-units 1 maximizam velocidade **[E: perf-book]**; já feito.
- `"z"` otimiza tamanho e pode custar velocidade; `"s"` permite mais inlining e vetorização **[E: perf-book]**.
- **Experimento P1**: `opt-level = 3` (ou `"s"`) por pacote para `browse-cdp`, `rowser-stream`, `browse-core`, `browse-relay`; medir criterion + tamanho de binário. Aceite: ≥1,1× mediana nos benches nomeados, sem p95 pior, binário ≤+10%.

## 4. Zero-copy real, FFI e IPC

### 4.1 Cadeia de cópias do frame (medida por leitura, não por profiler)

| # | Estágio | Código | O que acontece | Removível? |
|---|---|---|---|---|
| 1 | WS read → texto | `browser.rs:425-427` | `Message::Text(Utf8Bytes) → text.to_string()`: cópia do payload base64 inteiro | **sim**, parsear `&text` (Utf8Bytes deref `str`) |
| 2 | JSON parse | `browser.rs:431` | `serde_json::from_str::<Value>` aloca map + `String` base64 | parcial: envelope tipado/`RawValue` evita o mapa, não a string |
| 3 | fan-out | `browser.rs:452-461` | `params: value.get("params").cloned()` e depois clone por subscriber do `broadcast` | **sim**: `value` é owned (`remove`/`take`) e `params: Arc<Value>` torna fan-out O(1) |
| 4 | base64 decode | `screencast.rs:41-65` | decode aloca `Vec` do JPEG | inerente ao CDP (texto); `decode_slice` em buffer pré-alocado evita realocação |
| 5 | header+JPEG | `rowse-stream/protocol.rs:108-115` | `Vec::with_capacity(4+h+j)` + 3 `extend_from_slice` = cópia integral do JPEG | **sim**: `BytesMut` com prefixo reservado, decodificar o JPEG após o header, preencher o header in place, `freeze` |
| 6 | fila WS → socket | `server.rs:543` `Message::Binary(bytes.into())` | `Vec<u8> → bytes::Bytes` é O(1) **[E: docs.rs/bytes]**, write copia ao kernel | inerente |

Conclusão **[P]**: remover #1 e #3 é barato e seguro; #5 é uma segunda cópia removível com `BytesMut`. #4 é inerente ao protocolo CDP (base64 textual) enquanto o Chrome for o produtor.

### 4.2 bytes/BytesMut/Bytes

- `Bytes` = clone barato e fatiável da mesma memória; `BytesMut` = buffer único mutável **[E: docs.rs/bytes 1.12.2]**.
- No Rowser, `bytes` é dependência **só do relay**, para corpos HTTP (`serve.rs:14,353-354,535`) **[C]**; o caminho de frame usa `Arc<Vec<u8>>` **[C: server.rs:49-58]**.
- Regra: `Arc<Vec<u8>>` para JPEG imutável sem fatiamento; `Bytes` quando houver slice/view (crop, header prefix, HAR/body) ou fan-out por broadcast. Não converter tudo.
- `bytes 1.12.2` no ecossistema (2026-11-17); workspace usa 1.12.1 no lockfile **[C: rust-style-streaming §1.3]**.

### 4.3 zerocopy/rkyv/memmap2

- `zerocopy 0.8.66` (BSD-2/Apache/MIT): conversões `FromBytes/IntoBytes/TryFromBytes`, endianness e alinhamento verificados em compile time; mantido pelo Google, testado com Miri/Kani **[E: docs.rs/zerocopy]**.
  - **Uso plausível [P]**: header binário fixo de frame (magic/flags/seq/ts/crop/viewport) em vez do `FrameHeader` JSON; ler/escrever inteiros big-endian de protocolo; parsing de estruturas fixas de MKV/HAR.
  - **Não vale agora**: o header JSON tem ~200 B contra um JPEG de ~100 KB (0,2%); o ganho só aparece se o perfil mostrar serialização/desserialização do header.
- `rkyv 0.8.18` (MIT) = desserialização zero-copy de dados arquivados **[E: rkyv.org]**.
  - **Uso plausível [P]**: índices/artefatos imutáveis grandes em disco (índice de gravação, HAR, fixtures AX golden) com `memmap2 0.9.12` (MIT/Apache) **[E: docs.rs/memmap2]**.
  - **Não vale no frame path**: imprint é cifrado (zero-copy não atravessa a decifra), gravação MJPEG é sequencial, e rkyv adiciona formato/validação/unsafe ao pipeline. P2 com caso concreto.
- `memmap2` num arquivo que pode ser truncado é UB em potencial (SIGBUS na página não mapeada); só para artefatos imutáveis e com fallback de erro **[P]**.

### 4.4 Pipeline base64/JPEG

- Base64 do Chrome é obrigatório (CDP text) **[C]**; `base64` tem engines `Simd` AVX2/NEON (0.23.1 documentada; o workspace pina 0.22.1) **[E: docs.rs/base64][C: Cargo.lock:66-74]**. O threshold `BASE64_BLOCKING_THRESHOLD = 128 KiB` foi medido com o teste ignorado `measure_base64_decode` **[C: screencast.rs:33-37,434-462]**; manter.
- `hitl.rs:363` ainda faz `STANDARD.encode(&image.bytes)` na worker do Tokio **[C]**; para frames grandes é CPU na thread async (RA-STREAM-03 reportado como aplicado, mas o encode do HITL segue inline). Proposta: encode em `spawn_blocking` acima do mesmo threshold e/ou `encode_slice` em `String` pré-alocada.
- `encode_frame` (§4.1 #5) e o `base64` do crop do stream (`server.rs:152`, inline, sem threshold) são os próximos cortes.

### 4.5 FFI

- Hoje não há FFI C++ no caminho quente: CDP é WebSocket, PTY é libc, QuickJS é FFI via `rquickjs` **[C]**.
- `libc` já é usado (`browse-cdp/Cargo.toml`, relay) **[C]**; `bindgen` não é necessário até existir um header C novo.
- `cxx::bridge` é fase 6 e depende de P6-03; **não** introduzir FFI/CEF antes do gate **[C: PHASE-HANDOFF, ARCHITECTURE §4]**.
- QuickJS: a ponte JS↔host trafega JSON (`Value`) **[C: host.rs/engine.rs]**, uma serialização por operação; é custo de script, não de frame. Cap de heap 64 MiB/stack 1 MiB já existe **[C: engine.rs:21-22]**.

### 4.6 shm/memfd/rtrb e IPC

- `memfd_create` **é permitido** nos perfis seccomp default de Docker e containerd **[E: Docker seccomp docs]**. `rtrb 0.4.1` é ring buffer **SPSC** wait-free, capacidade fixa, sem alocação após criação **[E: docs.rs/rtrb]**.
- **Onde NÃO se aplica hoje [P]**: a fronteira que mais pesa é Chrome→relay, e o Chrome não expõe o buffer de pixel em shm para nós; só CDP/base64. Shm entre Raptors ou entre relay e cliente humano não existe: o cliente é um browser externo via WS loopback. Trocar `watch`/`mpsc` por `rtrb` dentro do mesmo processo não remove cópia nenhuma (o payload já é `Arc`).
- **Gatilho para reavaliar**: fase 6 (engine própria com `//content`) ou um processo separado de stream/recording que precise passar frames grandes. Aí sim: `memfd_create` + `rtrb`/ring em shm, com validação de tamanho, permissões e ciclo de vida (fd por lease). Sem esse gatilho, é complexidade e superfície de segurança sem ganho.

### 4.7 io_uring/monoio/glommio/thread-per-core vs Tokio

| Opção | Estado 2026 | Por que (não) agora |
|---|---|---|
| Tokio (atual) | 1.54.1 no lockfile **[C]**, ativo | epoll + work-stealing; cobre WS, CDP, PTY, timers; ecossistema maduro |
| io_uring direto (`io-uring 0.7.17`) | ativo **[E]**; kernel suporta | bloqueado pelo seccomp default de container **[E: Docker docs]**; só faz sentido com perfil próprio e ganho medido |
| `tokio-uring` | 0.5.0, 2024-05 **[E]** | parado; não trocar runtime inteiro |
| `monoio` | 0.2.4, 2024-08 **[E]** | thread-per-core + uring; parado; ecossistema pequeno |
| `glommio` | 0.9.0, 2024-03 **[E]** | idem; Linux-only |
| Thread-per-core em Tokio | config `worker_threads` + pinning | possível sem trocar runtime; ganho de p99 só com medição de migração/throttling |

- **Por que WS/TLS/Chrome CDP/PTY provavelmente continuam em epoll/Tokio [P]**: sockets de loopback e um único endpoint DevTools não geram IOPS de disco; o custo é round-trip do Chrome, não syscall. io_uring brilha em filas profundas de disco/fsync e batching; aqui o I/O é latência baixa e concorrência moderada.
- **Quando io_uring ajudaria [P]**: (a) fsync/gravação de recording em alta taxa; (b) store de imprint com muitos arquivos pequenos e fsync; (c) hash/cifra em lote de MBs; (d) HAR/network body dump em disco. Mesmo aí, o ganho precisa ser medido contra `spawn_blocking` + page cache.
- **Riscos**: seccomp (bloqueado por default), gVisor, `kernel.io_uring_disabled`, superfície de ataque histórica de escapes de container **[E: Docker docs cita moby#46762]**, portabilidade de kernel, maturidade das crates.

## 5. SIMD e hardware

| Alvo | Vale SIMD custom? | Alternativa existente | Evidência |
|---|---|---|---|
| base64 decode/encode | **não** | `base64` crate com engine `Simd` (AVX2/NEON runtime) **[E: docs.rs/base64]** | já é SIMD; medir antes de qualquer coisa |
| JPEG encode (crop) | **não agora** | `jpeg-encoder 0.6` escalar, mas roda em `spawn_blocking` **[C: raster.rs:247]** | SIMD JPEG é projeto grande; ganho só medido contra o piso de 46 ms |
| PNG decode/encode | **não** | `png 0.18` + `fdeflate` + `simd-adler32` com `opt-level=3` **[C: Cargo.toml:53-69]** | já otimizado |
| AX prune/parse | **improvável** | layout/borrow/SmallVec (§3) | JSON parse é dominante; SIMD não atravessa ponteiros de `Value` |
| sha256 (browse-core) | **talvez** | `sha2` usa SHA-NI/aarch64-sha2 **[E: docs.rs/sha2]** | hand-rolled não usa hardware **[C: sha256.rs:32-63]**; medir 1 MB |
| CDP frame JSON | **talvez** | `serde_json` @ opt-level 3 **[C]**; alternativas `simd-json`/`sonic-rs` | só se o perfil mostrar parse >10% do frame; mais uma dep/unsafe |
| checksums CRC/Adler | **não** | `crc32fast`/`simd-adler32` já no profile **[C]** | já há crates otimizados |

- `std::simd` em 2026: nightly-only **[E: std 1.100.1 simd docs]**, portanto fora do pin 1.99.1 stable **[C]**. Em stable: `std::arch::{x86_64,aarch64}` com `unsafe`, `#[target_feature]` e detecção em runtime (`is_x86_feature_detected!`, `is_aarch64_feature_detected!`) **[P]**.
- Portabilidade: todo código SIMD precisa de fallback escalar e teste em aarch64; `target-cpu=native` não pode entrar no binário distribuído **[E: perf-book]**.
- Segurança/unsafe: intrínsecos exigem `unsafe`; Miri não modela todos; fuzz + testes de equivalência escalar↔SIMD são obrigatórios **[P]**.

## 6. Cruzamento com arquitetura e fases do Rowser

Estado atual: fases 0–5 integradas atrás de flag, fase 6 não iniciada (gate P6-03) **[C: ARCHITECTURE.md §1-§4]**. Backpressure do CDP já aplicado em código (`f4312f1`) **[C: ARCHITECTURE.md header]**; RA-STREAM-05/07 aparecem **implementados no código** (`network.rs:514`, `console.rs:104`, `server.rs:209-272`) embora `RESEARCH-ACTIONS.md` os liste pendentes **[C: docs defasadas]**. Re-verificar antes de contar como feito. `rowse-part` (citado no brief) não existe no workspace atual **[C: rust/crates/]**; nada a avaliar nele.

### 6.1 Tabela P0/P1/P2

| ID | Item/lane | (a) Ganho esperado (hipótese) | (b) Risco/unsafe/portab. | (c) Aceite/medição | (d) Esf. | (e) Fase |
|---|---|---|---|---|---|---|
| PF-P0-01 | Baseline criterion dos 5 hotspots (`frame_encode`, `base64_decode`, `jpeg_crop_encode`, `ax_prune`, `imprint_encrypt`) + histograma p99 de input/frame | torna todo o resto decidível | nenhum (aditivo, `benches/`) | benches rodam no CI/lane; números anexados | M | F1/F3/F4 |
| PF-P0-02 | Profile de alocação (dhat) de 1 frame de screencast + 1 drag + 1 AX snapshot | identifica o custo real de malloc/cópia | nenhum | bytes/op e blocos/op por site | S | F1/F4 |
| PF-P1-01 | Cortar `text.to_string()` e mover `params` em `browser.rs:425-463` | −1 a −2 cópias do payload/frame | baixo; sem unsafe | dhat bytes/frame −≥1 payload; p99 sem regressão | S | F1 |
| PF-P1-02 | `params: Arc<Value>` (ou `Bytes` cru) no `CdpEvent` | fan-out O(1); memória por subscriber cai | médio: muda API de eventos em vários pumps | RSS com subscriber lento flat; alloc/frame −N | M | F1 |
| PF-P1-03 | `encode_frame` com `BytesMut` + prefixo reservado (`protocol.rs:108-115`) | elimina 1 cópia integral/frame | baixo | bench `frame_encode`: 0 cópia extra; p99 ok | S | F4 |
| PF-P1-04 | `hitl.rs:363` base64 encode fora da worker (threshold) | worker livre em frames grandes | baixo | p95 de comando CDP sem regressão; p99 do HITL | S | F4 |
| PF-P1-05 | `opt-level = 3` por pacote quente (browse-cdp, rowser-stream, browse-core) | 5–20% em código quente **[P]** | binário maior; medir | ≥1,1× mediana nos benches; p95 não pior; binário ≤+10% | S-M | F1/F4 |
| PF-P1-06 | Experimento de alocador global (mimalloc → tikv-jemalloc) | p99 −X% por contenção de malloc **[P]** | licença ok; binário maior; RSS pode subir | p99 −10% ou RSS −10% com throughput igual | M | F1 |
| PF-P1-07 | `AxNode.bounds: Option<Rect>` e `FrameHeader.kind` sem `String` | menos alocações/AX e/frame; tipo menor | baixo | bench ax_prune; bytes/nó | S | F3/F4 |
| PF-P1-08 | `MAX_AX_BYTES`/`MAX_AX_NODES` por aba/snapshot + reserva RAII | footprint previsível; erro tipado | baixo | teste de estouro; RSS flat no soak | S-M | F3 |
| PF-P2-01 | `ax_state`/`ax_text` com `&str`/`SmallVec`; adjacência de `ax_depths` sem `Vec` por nó | ax_prune −≥20% **[P]** | baixo | bench ax_prune ≥1,3× | S | F3 |
| PF-P2-02 | FxHash em `Pending` e índices AX internos | hash some do perfil | baixo (chaves internas) | perfil antes/depois | S | F1/F3 |
| PF-P2-03 | sha256: usar `sha2` (SHA-NI) em vez do hand-rolled + `hex` sem `format!` | hash grande mais rápido; menos alloc | dep já existe no workspace | bench sha256 1 MB ≥1,5× | S | F2/F5 |
| PF-P2-04 | Header binário fixo via `zerocopy` | 200 B→~40 B/frame; sem JSON | baixo (campos fixos) | só se header >5% do frame encode | M | F4 |
| PF-P2-05 | `rkyv`+`memmap2` para índice de gravação/HAR/fixtures | leitura zero-copy de artefatos grandes | formato novo/unsafe; não no frame path | caso concreto com bench de load | M | P2 |
| PF-P2-06 | Arena bumpalo para parse transitório de AX/tokens | menos alloc/free no snapshot | `!Sync`, lifetime novo | ax_prune ≥1,3× | M | F3 |
| PF-P2-07 | rtrb/memfd para IPC de frames **quando houver processo separado** | zero-copy entre processos | shm é fronteira de segurança; só com gate | só com fase 6 ou split de processo | L | F6 |
| PF-P2-08 | Spike isolado de io_uring para recording/imprint store | fsync em lote | seccomp bloqueia por default; crate de runtime parada | ganho ≥10% em p99 de fsync ou no-go | M | P2 |

### 6.2 O que NÃO fazer agora

- Trocar o runtime inteiro (Tokio→monoio/glommio/tokio-uring) sem gatilho medido e sem resolver seccomp.
- Trocar o alocador global sem bench; e nunca esperar que isso reduza o RSS do Chrome.
- Escrever SIMD/unsafe custom (base64, JPEG, hash) quando crates otimizadas já cobrem.
- `zerocopy`/`rkyv` para dados pequenos ou JSON de controle; adicionam formato e unsafe sem ganho.
- shm entre Raptors/Chrome ou relay/cliente sem um gate de segurança e um processo separado de verdade.
- FFI/CEF/`//content` antes de P6-03 (§4.5).
- Converter `Arc<Vec<u8>>` em `Bytes` "porque é moderno": o gate é a cópia eliminada comprovada.
- Rayon/`crossbeam`/`flume` sem caso MPMC/CPU-bound medido (já é a regra de `RESEARCH-SYNTHESIS`).

## 7. Plano de experimentos baratos (P0/P1), em ordem

1. **E0 — Baseline (P0).** Criar `benches/` com criterion 0.8.2 para `encode_frame`, `base64_decode` 15/100 KB, `jpeg_crop_encode` 320×120/1280×720, `ax_prune` 5k nós, `imprint_encrypt` 1/8 MB; harness de histograma (hdrhistogram ou buckets próprios) para input→CDP→paint e frame→ack. Registrar commit, data, máquina, `cpu.stat` e N. **Aceite**: baseline reproduzível em 2 runs com mediana ±5% (ou iai para baixa variância).
2. **E1 — Alocação (P0).** dhat-rs nos três cenários; top 10 sites por bytes e blocos. **Aceite**: relatório com bytes/frame e bytes/drag; identifica quem domina (esperado: base64 String/Value e encode_frame) **[P]**.
3. **E2 — opt-level (P1).** Build com `[profile.release.package.browse-cdp] opt-level = 3` etc.; rodar E0. **Go**: ≥1,1× mediana em ≥3 benches, p95 não pior, binário ≤+10%. **No-go**: fechar e documentar.
4. **E3 — Alocador (P1).** `mimalloc` como `#[global_allocator]` num binário de bench (não no produto ainda); repetir E0 + RSS. **Go**: p99 −10% em input/frame **ou** RSS −10%, throughput igual. **No-go**: manter glibc. Se go, repetir com `tikv-jemallocator` e escolher.
5. **E4 — Cópias (P1).** PF-P1-01 + PF-P1-03 num branch/feature; comparar dhat bytes/frame e p99. **Go**: ≥2 cópias/frame a menos, p99 sem regressão >2%.
6. **E5 — Fan-out (P1).** PF-P1-02 (`Arc<Value>`); medir RSS com subscriber lento e alloc/frame. **Go**: alocações/frame −≥3 e p99 −5%.
7. **E6 — Micro SIMD/hash (P2).** Só com perfil mostrando ≥5% no alvo; comparar `sha2` vs hand-rolled, base64 engine, e (só então) `simd-json`/`sonic-rs` num branch. **Go**: ≥1,3× com testes de equivalência.
8. **E7 — AX layout/arena (P2).** PF-P2-01/06; bench `ax_prune` e RSS de 100 snapshots. **Go**: ≥1,3× ou −10% RSS.
9. **E8 — io_uring (P2, só com gatilho).** Se p99 de fsync de recording/imprint store for alvo medido: spike isolado em `/tmp` com perfil seccomp que permita os 3 syscalls, comparando `spawn_blocking+fsync` vs uring. **No-go** default se seccomp bloquear ou ganho <10%.

Critérios go/no-go consolidados **[P]**: ganho ≥10% no p99 do alvo **sem** piorar p95 e **sem** regressão de segurança/portabilidade; ou ≥1 cópia/frame eliminada sem regressão; ou RSS −10% flat. Fora disso: fechar como "não fazer" com a tabela anexada (sucesso de lane, não falha).

## 8. Riscos, limites e ameaças à validade

- **Container 8 GB/8 CPU com cgroup quota**: throttling de CPU (100 ms period) pode criar p99 de dezenas de ms; ler `cpu.stat` (`nr_throttled`/`throttled_usec`) em todo run **[E: cgroup-v2 docs]**.
- **Ruído de vizinhos**: outras lanes, Chrome de teste e o watchdog de trabalho paralelo competem; coordenar janelas e registrar carga.
- **Chrome é não determinístico**: compositor, GC, fontes, rede; p99 de captura varia por versão (pin 159) e por página.
- **Medidas de debug vs release**: invalidam qualquer conclusão; sempre release.
- **p99 com N pequeno**: reportar N e IC; não vender p99 de 50 amostras.
- **Benchmark sintético**: frames de cores planas subestimam banda e superestimam fps; usar corpus real antes de dimensionar.
- **perf bloqueado no container**: usar host/iai/dhat; não concluir "sem perfil" que não há custo.
- **Hashing/SIMD/allocator**: podem melhorar throughput e piorar p99 (ou vice-versa); sempre comparar distribuições.
- **Unsafe/UB**: modelos de aliasing ainda são área de pesquisa — Stacked Borrows é o mais desenvolvido **[E: UCG glossary]** e Tree Borrows é um modelo alternativo em desenvolvimento **[P]**; Miri não cobre intrínsecos; code review + fuzz + testes escalares são parte do custo.
- **Manutenção/supply**: `jemallocator` parado, `monoio/glommio/tokio-uring` parados, `smallvec 2.0` ainda RC; qualquer dep nova é superfície de supply chain e licença (checar `cargo deny`).
- **Portabilidade**: todo ganho deve ser re-medido em aarch64 (o deploy futuro Hetzner pode ser ARM CAX11) **[C: ARCHITECTURE.md §6]**; SIMD x86-only precisa fallback.
- **Viés de leitura**: este documento leu código num SHA específico; docs podem estar defasadas (ex.: RA-STREAM-05/07) **[C]**.

## 9. Fontes (acesso 2026-12-15)

| Fonte | URL | Uso/limitação |
|---|---|---|
| The Rust Performance Book | https://nnethercote.github.io/perf-book/ (heap-allocations, hashing, type-sizes, build-configuration, benchmarking) | [E]; capítulos lidos na íntegra |
| The Rustonomicon | https://doc.rust-lang.org/nomicon/ (aliasing, repr-rust, other-reprs, subtyping, ownership, uninitialized) | [E]; não há capítulo de Stacked Borrows nesta edição |
| Unsafe Code Guidelines Reference | https://rust-lang.github.io/unsafe-code-guidelines/glossary.html | [E]; aliasing/provenance/UB; Stacked Borrows = modelo mais desenvolvido |
| Rust std `simd` docs | https://doc.rust-lang.org/std/simd/index.html | [E]; `portable_simd` experimental (#86656) na 1.100.1 |
| portable-simd | https://github.com/rust-lang/portable-simd | [E]; projeto ativo, API ainda unstable |
| Docker seccomp docs | https://docs.docker.com/engine/security/seccomp/ | [E]; io_uring_* bloqueados por default; memfd_create permitido |
| containerd default seccomp | https://github.com/containerd/containerd/pull/9320 | [E]; io_uring removido do RuntimeDefault (mergeado 2023-11) |
| cgroup v2 docs | https://docs.kernel.org/admin-guide/cgroup-v2.html | [E]; campos de `cpu.stat` |
| crates.io API | https://crates.io/api/v1/crates/{nome} | [E]; versões/datas/licenças de todas as crates citadas (2026-12-15) |
| base64 docs | https://docs.rs/base64/latest/base64/ | [E]; engines SIMD AVX2/NEON, `simd-unsafe` default; `decode_slice`/`encode_slice` sem alloc |
| sha2 docs | https://docs.rs/sha2/latest/sha2/ | [E]; backends SHA-NI x86, aarch64-sha2 |
| bytes docs | https://docs.rs/bytes/latest/bytes/ | [E]; `Bytes`/`BytesMut` zero-copy, 1.12.2 |
| bumpalo docs | https://docs.rs/bumpalo/latest/bumpalo/ | [E]; bump de fase, `!Sync`, allocator_api nightly/allocator-api2 |
| zerocopy docs | https://docs.rs/zerocopy/latest/zerocopy/ | [E]; 0.8.66, conversões zero-cost, Miri/Kani |
| rkyv book | https://rkyv.org/ | [E]; arquivamento zero-copy; 0.8.18 |
| memmap2 docs | https://docs.rs/memmap2/latest/memmap2/ | [E]; `Mmap`/`MmapMut`/`MmapOptions`; 0.9.12 |
| rtrb docs | https://docs.rs/rtrb/latest/rtrb/ | [E]; SPSC wait-free, capacidade fixa, sem alloc após criação; 0.4.1 |
| Criterion book | https://bheisler.github.io/criterion.rs/book/analysis.html | [E]; amostras em lote, regressão, mean/median/MAD; não p99 |
| Gil Tene, How NOT to Measure Latency | https://www.infoq.com/presentations/latency-response-time/ | [E] para o conceito de coordinated omission/percentis; a página traz só resumo/bio |
| Rowser docs | `/tmp/opencode/rowser-integration/docs/rowser/*.md` | [C]; contrato local |
| Rowser código | `/tmp/opencode/rowser-integration/rust/crates/*` @ `6610597` | [C]; linhas citadas no texto |
| Pesquisas irmãs | `stream-research.md`, `rust-research-report.md`, `rust-style-streaming-research.md`, `rust-engines-research.md` | [C]; números [E] de terceiros citados com a fonte original |
