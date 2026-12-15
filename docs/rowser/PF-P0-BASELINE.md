# Rowser — PF-P0 baseline (PF-P0-01/PF-P0-02) + estado do P6-01

> Lane `research-pf`, 2026-12-15, worktree `/tmp/opencode/research-pf` (branch `research-pf`) @
> `07b2f3c` (`07b2f3cb6554ad0ee1e690bca7b0a26612ca457c`, merge `p3-core`). Somente medição: nenhum corte
> PF-P1 aplicado, nenhuma produção alterada, **P6-02 não iniciado e P6-03 intocado**. Sem rede externa,
> contas, relay vivo, browser do operador, segredo ou PII; Chrome (só para o P6-01) foi o headless
> próprio `/tmp/opencode/chrome/chrome-linux64/chrome`.
>
> Marcadores: **[E]** medido nesta lane · **[C]** lido no código/docs local · **[P]** proposta/leitura
> (não é medição). Os números PF-* valem para **este** host/commit/perfil; não comparar com outra lane.

## 1. Escopo

- **PF-P0-01**: baseline dos 5 hotspots (`frame_encode`, `base64_decode`, `jpeg_crop_encode`,
  `ax_prune`, `imprint_encrypt`) com distribuição p50/p95/p99/p999, N e fixture reprodutível.
- **PF-P0-02**: viabilidade do profile de alocação `dhat` (frame/drag/AX) e, como ele está bloqueado,
  uma estimativa claramente rotulada (bytes retidos por op) + contagem analítica de alocações [C].
- **P6-01**: registrar o estado do baseline de 1 host e o requisito/plano do corpus ≥200 sessões;
  subamostra local (1 sessão × 2 configurações) re-medida no commit atual.
- Não faz parte: aplicar PF-P1, iniciar P6-02, tocar P6-03/CEF/`//content`/C++.

## 2. Método e ambiente

- **Harness (novo, untracked, só medição)**: `rust/crates/browse-relay/tests/pf_baseline.rs`
  (frame encode, base64 decode, AX prune 5k, imprint encrypt, drag interpolate, proxies de alocação) e
  `rust/crates/browse-cdp/tests/pf_baseline.rs` (crop + JPEG encode espelhando
  `browse-cdp/src/raster.rs:60-70,72-83`). Nenhum arquivo de produção, `Cargo.toml` ou lock foi editado.
- **Perfil**: `cargo test --release` usa o `[profile.release]` do workspace (`opt-level="z"`, LTO fat,
  `codegen-units=1`, `panic="abort"`; deps quentes em `opt-level=3`). Test binaries usam
  `panic=unwind` (Cargo ignora `panic=abort` para testes), o que não muda a medição de tempo.
- **Amostragem**: `Instant` antes de cada op, warmup, percentil por posto
  (`sorted[len*p/100]`). N em `PF_SAMPLES` (default: 1000-2000 conforme a op; 100 para 8 MiB);
  em build debug o harness roda 2-3 amostras (não é comparável e não pesa no G2).
- **Fixtures**: JPEG sintético de 100 KiB/1 MiB (frame), base64 de 15/100 KiB, árvore AX de 5.000 nós
  (roles variados, `StaticText` filho de `textbox`, `ignored` 1/7, focused 1/20, backend id 2/3),
  plaintext de 1 MiB/8 MiB (imprint), drag (10,10)→(300,220) a 16 px, viewport RGBA 1280×720 com
  gradiente (crop 320×120 e 1280×720, quality 80).
- **Ambiente [E]**: AMD EPYC 9655P, 48 vCPUs visíveis, cgroup 8 CPU / 8 GB, Linux 6.18.15, rustc/cargo
  1.99.1, 2026-12-15. `cpu.stat` antes/depois dos runs: `nr_throttled` delta **0**,
  `throttled_usec` delta **0** (sem throttling do cgroup; ainda há ruído de container nos p999).
- **Comandos** (cwd `rust/`, env `CARGO_HOME=/root/.cargo RUSTUP_HOME=/root/.rustup
  PATH=/root/.cargo/bin:$PATH CARGO_TARGET_DIR=/tmp/opencode/target-research-pf CARGO_BUILD_JOBS=2
  HOME=/tmp/opencode/home-research-pf`):

```text
cargo test --release -p browse-relay --test pf_baseline --locked --offline -- --nocapture --test-threads=1
cargo test --release -p browse-cdp   --test pf_baseline --locked --offline -- --nocapture --test-threads=1
```

- **Logs**: `/tmp/opencode/research-pf-logs/pf-baseline-relay.log`,
  `pf-baseline-cdp.log`, `cpu-before/after-{relay,cdp}.txt`, `p6-01-headless-tells.log`.

## 3. PF-P0-01 — baseline dos 5 hotspots [E]

Tempos por op (N amostras, release). `ax_prune` = 5.000 nós; jpeg = crop+encode RGBA quality 80.

| Hotspot | Fixture | N | p50 | p95 | p99 | p999 | max |
|---|---|---|---|---|---|---|---|
| `frame_encode` | JPEG 100 KiB | 2000 | 2,00 µs | 2,44 µs | 4,84 µs | 188,8 µs | 188,8 µs |
| `frame_encode` | JPEG 1 MiB | 2000 | 21,41 µs | 32,12 µs | 174,3 µs | 961,8 µs | 961,8 µs |
| `base64_decode` | payload 15 KiB | 2000 | 5,03 µs | 5,29 µs | 8,19 µs | 73,7 µs | 73,7 µs |
| `base64_decode` | payload 100 KiB | 2000 | 47,19 µs | 62,27 µs | 93,5 µs | 284,5 µs | 284,5 µs |
| `jpeg_crop_encode` | 320×120, q80 | 2000 | 577,7 µs | 902,1 µs | 1,147 ms | 2,362 ms | 2,362 ms |
| `jpeg_crop_encode` | 1280×720, q80 | 1000 | 12,28 ms | 17,08 ms | 19,16 ms | 28,08 ms | 28,08 ms |
| `ax_prune` | 5000 nós (4440 kept) | 1000 | 3,037 ms | 5,968 ms | 7,665 ms | 10,89 ms | 10,89 ms |
| `imprint_encrypt` | 1 MiB | 300 | 8,97 ms | 10,60 ms | 12,55 ms | 13,68 ms | 13,68 ms |
| `imprint_encrypt` | 8 MiB (cap) | 100 | 70,37 ms | 81,19 ms | 88,42 ms | 88,42 ms | 88,42 ms |
| `drag_interpolate` | 23 pontos, 16 px | 2000 | 120 ns | 140 ns | 150 ns | 8,41 µs | 8,41 µs |

Leitura:

- **`jpeg_crop_encode` 1280×720 é a op mais cara de ponta** (p50 12,3 ms): o encode JPEG domina, e
  `jpeg-encoder` **não** está na lista de deps quentes com `opt-level=3` (`rust/Cargo.toml:50-78`) —
  é um candidato direto de PF-P1-05 (medir antes/depois com este harness).
- **`ax_prune` 5k**: p50 ~3 ms por snapshot no processo do relay. Não é o p95 de 500 ms do §12-3
  (que é ponta-a-ponta com Chrome, `tests/ax_e2e.rs`), mas é o custo Rust que sobra para PF-P2-01/06.
- **`imprint_encrypt` 8 MiB** (p50 ~70 ms) é o custo de CPU do clone/gravação no cap máximo;
  ChaCha20-Poly1305 + base64: qualquer corte futuro (ex.: base64 fora da worker) precisa medir aqui.
- **`frame_encode`** p50 é barato (2 µs/21 µs para 100 KiB/1 MiB), mas o tail (p999 189 µs/962 µs) é
  alocação/page-fault da cópia integral do JPEG: é exatamente a cópia que PF-P1-01/03 removem; o gate
  é o dhat (hoje bloqueado, §4) e o p99 sem regressão.
- **`base64_decode` 100 KiB** p50 47 µs: acima do threshold de 128 KiB o caminho real ainda vai para
  `spawn_blocking` (`browse-cdp/src/screencast.rs:37-62`); medi aqui só a decodificação pura.
- **Gap do histograma p99 de input/frame**: o lado frame do relay foi medido (`frame_encode`); o
  input→CDP→paint exige Chrome + relay vivo e **não** foi medido nesta lane. Evidência anterior [C]:
  `HUMAN-CONTROL.md` §12 mediu p95 input→paint 54-71 ms contra gate de 250 ms; o piso de captura é
  ~46 ms do compositor. Próximo passo: harness de histograma com Chrome headless próprio + relay
  local, buckets próprios (hdrhistogram não está no cache offline).

## 4. PF-P0-02 — dhat frame/drag/AX: viabilidade e proxy

**dhat BLOCKED nesta lane [E]**:

- `dhat` (e `criterion`/`hdrhistogram`) **não estão no cache offline** do cargo
  (`/root/.cargo/registry/cache/index.crates.io-*/`: 251 crates, nenhum desses); adicionar dependência
  exigiria rede e `Cargo.toml`/lock, que a lane não possui (CONTRACT §Owned files).
- Não há `valgrind`/`heaptrack`/`perf` no container para um profile externo.
- Contar alocações com um `#[global_allocator]` exigiria `unsafe`, proibido na lane.

**Proxy claramente rotulado (NÃO é dhat) [E]**: bytes **retidos** pela saída de cada op
(capacidade real, não estimativa), sem alocações transitórias:

| Cenário | Bytes retidos/op | Composição |
|---|---|---|
| frame encode (JPEG 100 KiB) | 102.658 B | `Vec` de saída = 4 + header 254 + 102.400 (capacidade exata) |
| base64 decode (100 KiB) | 102.402 B | `Vec` decodificado (capacidade 2 B acima do len) |
| AX prune 5k | 474.500 B | 280.000 B de slots `AxPrune` (5000×56) + 194.500 B de `role`/`name` |
| imprint encrypt 1 MiB | 1.398.243 B | ciphertext base64 1.398.124 + sha256 64 + aad 33 + id |
| drag 23 pontos | 368 B | `Vec<(f64,f64)>` 23×16 |

**Contagem analítica de alocações [C]** (lida no código; não medida):

- `encode_frame` (`rowser-stream/src/protocol.rs:108-115`): ≥2 alocações (header `to_vec` + `Vec` de
  saída) e **1 cópia integral do JPEG** (`extend_from_slice`) por frame.
- `base64_decode` (`browse-cdp/src/screencast.rs:41-62`): 1 alocação de saída (a string base64 de
  entrada já vem alocada do parse CDP).
- `jpeg_crop_encode` (`browse-cdp/src/raster.rs:72-83,60-70`): 1 `Vec` de crop (3,69 MB em 1280×720)
  + crescimento do `Vec` de saída do encoder + buffers internos do `jpeg-encoder`.
- `ax_prune` (`browse-relay/src/rowse.rs:733-787`): `HashMap` de índice, `Vec<String>` de roles,
  `HashSet` de hidden/seen, `stack`, e a saída com 2 `String` por nó.
- `imprint_encrypt` (`rowser-imprint/src/crypto.rs:78-134`): buffer do ciphertext (1 MiB + tag),
  `String` base64 (1,4 MiB), sha256/aad; nonce via RNG do sistema por op.

**Gap**: blocks/op por site e alocações transitórias não foram medidos; sem dhat não há atribuição por
call site. Próximo passo: quando a lane dona permitir `Cargo.toml` + rede, adicionar `dhat 0.3.3` como
dev-dependency num crate de harness e rodar os 3 cenários (1 frame, 1 drag, 1 AX snapshot) com
`dhat::Profiler`; os proxies acima dão o número de referência para comparar.

## 5. P6-01 — estado do baseline e corpus ≥200 sessões

- **Baseline de 1 host (herdado)**: `docs/rowser/P6-01-HEADLESS-TELLS.md` @ `e87932d` (Chrome 159
  headless do Raptor). Continua sendo **1 host, 1 versão, 1 Raptor por configuração**, sem site
  anti-bot real: **não satisfaz** o corpus do P6-01 (ROADMAP §9; RA-ENG-07).
- **Re-medição local nesta lane [E]** (subamostra): `cargo test --release -p browse-cdp --test
  headless_tells --locked --offline -- --nocapture --test-threads=1` com `OPENCODE_BROWSER_CHROME`/
  `BROWSE_TEST_CHROME` próprios → **1 passed, 0 failed em 0,92 s** @ `07b2f3c`. Valores confirmam o
  doc: `webdriver=true`; UA `HeadlessChrome/159…` no default (o Flank troca para `Chrome/159…`);
  `screen 800×600` com janela 1280×720 (`innerHeight 577`); `webgl.available=false`; `webgpu=true`;
  `hardwareConcurrency 48`/`deviceMemory 32` (host); TZ `UTC` no default e `America/Sao_Paulo` no
  Flank; `ua_data.brands` vazio no Flank. Log: `p6-01-headless-tells.log`.
- **Requisito do corpus formal**: ≥200 sessões por configuração, 1 Raptor por sessão, registrando por
  sessão status HTTP/redirects/headers de challenge/iframes/403/429, classificando `ok` × `bloqueado`,
  com a sonda de tells na mesma sessão e separação de reputação de IP (plano em
  `P6-01-HEADLESS-TELLS.md` §7). **Não medido aqui**: exige sites reais/rede/contas e Chrome em
  escala; a subamostra local de 1 sessão não decide o gatilho 2 (>30% bloqueadas ou >100
  Raptors/host).
- **Gatilho**: P6-01 formal só abre com o corpus; **P6-02 não foi iniciado** e **P6-03 segue
  intocado**.

## 6. Limitações e riscos

- Container compartilhado (8 CPU/8 GB): cauda instável (p999 acima) mesmo sem throttling; p99 de
  `ax_prune` e `jpeg` deve ser lido como ordem de magnitude, não como promessa.
- Fixtures sintéticas: JPEG/RGBA de gradiente e AX de 5.000 nós gerado; não substituem frame real de
  screencast nem árvore AX de página real. Os números servem para comparar antes/depois na mesma
  fixture, não para prever produção.
- `cargo test --release` mede o binário de teste (panic unwind, harness libtest): diferença
  desprezível para tempo, mas o binário do produto tem `panic=abort`/LTO próprios.
- dhat bloqueado (§4): qualquer corte PF-P1 que dependa de contagem de alocações fica sem gate até a
  dependência ser permitida; o proxy de bytes retidos não conta alocações transitórias.
- P6-01: 1 host/1 versão sem site anti-bot; nenhum número de % de bloqueio ou Raptors/host existe.

## 7. Próximo passo

1. **PF-P1 só depois deste baseline**: PF-P1-01/03 (cópias do frame) comparando `frame_encode` p99 e o
   proxy de bytes; PF-P1-05 (`opt-level=3` para `jpeg-encoder`) medindo `jpeg_crop_encode`; PF-P1-04
   (base64 do HITL) com o mesmo harness. Aceite do doc: p99 sem piorar e ≥1 cópia/frame a menos.
2. **PF-P0-02 formal** quando `dhat` for permitido (dev-dep + rede): 3 cenários, top-10 sites.
3. **Histograma p99 input/frame** com Chrome headless próprio + relay local (buckets próprios).
4. **P6-01 formal** só quando houver corpus ≥200 sessões; P6-02 aguarda o gatilho 2; P6-03 é do
   operador.
