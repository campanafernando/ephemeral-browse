# Rowser — Fase 6 (Engine): consolidação Wave 1 + p6-05b + avaliação §12-6

> Lane `p6-docs`, 2026-12-15 (follow-up final com a `p6-05b-content-engine`).
> Consolida a evidência **medida** das lanes Wave 1
> (`p6-01-tells`, `p6-02-engine-eval`, `p6-04-scaffold`, `p6-05-engine-trait`),
> integradas @ `b6398f3`, e da Wave 2 `p6-05b-content-engine` (commit `46f4406`,
> integrada em `rowser-integration` @ `2716885`). Fontes primárias:
> [`P6-01-CORPUS.md`](P6-01-CORPUS.md), [`ENGINE-EVAL.md`](ENGINE-EVAL.md) e os
> relatórios de lane em `/var/tmp/fefo/ephemeral/rowser-20261215/`
> (`p6-01-tells-report.md`, `p6-02-engine-eval-report.md`,
> `p6-04-scaffold-report.md`, `p6-05-engine-trait-report.md`,
> `p6-05b-content-engine-report.md`).
>
> **Estado em uma frase:** a Fase 6 está **ativa por diretiva registrada do
> operador**, a Wave 1 entregou corpus, avaliação CEF, scaffold `cxx` e a
> fronteira `trait Engine`, e a `p6-05b` ligou o `ContentEngine` a um
> processo host por protocolo JSONL fechado com **paridade de contrato de
> fronteira e rollback provados sobre um host double em memória** (§6); o
> critério **§12-6 continua não fechado** (tabela no §7) — gatilhos sem
> evidência completa, CEF recomendado (não preterido) e nenhum host
> CEF/Chromium real medido. Nenhuma afirmação deste doc declara aceite
> formal do operador nem fecha a fase.

## 1. P6-03 — diretiva do operador registrada (não é aceite formal)

- **Diretiva 2026-12-15 ~21:25 UTC** (via sessão da Fase 5): preparar e iniciar
  uma **nova sessão top-level** (não subagent), com o mesmo modelo
  orquestrador `opencode-go/deepseek-v4.1-flash#max`, handoff estruturado e
  frentes paralelas com subagents para **executar e concluir a Fase 6**.
  Registro em `PHASE-6-HANDOFF.md` §0/§2 e em `phase6/README.md` do handoff.
- Isto registra o **P6-03 (go do operador)** para abrir/executar a Fase 6. Ele
  **não** declara, por si só, que os 3 gatilhos do
  [`ARCHITECTURE.md`](ARCHITECTURE.md) §4 estejam satisfeitos/assinados como
  evidência técnica, nem é o **aceite formal** de fases 0–6 (que continua
  sendo do operador). Os gatilhos são medidos item a item no §7 deste doc,
  sem inventar números.

## 2. P6-01 — corpus de detecção e capacidade (medido, com ressalva central)

Detalhe completo em [`P6-01-CORPUS.md`](P6-01-CORPUS.md) (lane `p6-01-tells`,
commit `229ff04`, merge `b6398f3`; teste
`browse-cdp/tests/detection_matrix.rs`, 2 testes, Chrome for Testing
159.0.8154.59 headless próprio).

- **216 sessões** = 14 fixtures loopback (7 rotas × default/Flank) + 202
  públicas sem login (31 URLs × 6 default + 8 URLs × 2 Flank sem override de
  UA). Sessão = 1 Raptor novo + 1 aba + 1 URL + 1 sonda; ~264,5 s
  (~1,22 s/sessão).
- Fixtures: **14/14** classificações batem com a expectativa determinística.
- Público: **121 ok · 81 blocked · 0 inconclusive ⇒ 40,1% bloqueado**
  (`blocked/(blocked+ok)`); default 40,9% (76/186), Flank 31,2% (5/16).
  Status HTTP: 200:141 · 202:1 · 403:54 · 429:6.
- Tells: `webdriver=true`, UA `HeadlessChrome`, tela 800×600 e WebGL
  indisponível em **202/202** sessões públicas; plugins 5; hardware 48/32 GB
  (190) ou `deviceMemory` null (12). **Nenhum tell discrimina bloqueio** —
  as 81 bloqueadas e as 121 ok têm os mesmos tells.
- Capacidade (ondas 1/2/4, 7 Raptors): PSS por Raptor **p50 236.205 KB
  (~231 MB) / p95 381.160 KB (~372 MB)**; startup p50 158 ms / p95 181 ms;
  PSS total da onda 4 = 912 MB; ~153 tarefas por Raptor. Host: 48 CPUs,
  322 GB totais, 121.624 MB `MemAvailable`; orçamento fixado de 8 GB ⇒
  **22 Raptors por memória (8 GB), 81 a 25% do disponível, ~6 pelo cgroup
  `pids.max=1000` compartilhado; máximo concorrente medido com segurança = 4**.

**Ressalvas que impedem ler o número como gatilho satisfeito:**

- A **atribuição do bloqueio a tells não foi provada**: egresso único, sem
  proxy limpo/perfil novo para separar reputação de IP de tell. Na
  pré-seleção, `curl` do mesmo host já recebia 403 de
  stackoverflow/zillow/datadome/akamai/paypal/ebay. O termo >30% foi
  excedido numericamente (40,1%), mas o gatilho 2-A («bloqueadas **por
  tells** CDP/headless») fica **indefinido**, não satisfeito.
- **>100 Raptors/host não foi demonstrado**: a memória permitiria 81 a 25%
  do disponível; o limite prático aqui é o cgroup de pids (1000 tarefas
  compartilhadas ⇒ ~6, teto seguro medido 4; uma onda 8 estourou o cgroup
  com `fork: Resource temporarily unavailable`, registrado sem skip).
- 1 versão de Chrome/1 host; p95 de capacidade com 7 amostras; Flank só
  16 sessões; sem páginas logadas, sem fingerprint de rede/TLS e sem
  resolver captcha. Próximo passo da lane: repetir com **egresso
  controlado** (proxy limpo + perfil novo × atual) e, para o número de
  >100, host sem esse cap de pids.

## 3. P6-02 — CEF vs `//content`: CEF medido e **recomendado** (não preterido)

Detalhe completo em [`ENGINE-EVAL.md`](ENGINE-EVAL.md) (lane
`p6-02-engine-eval`, commit `fa6a375`, merge `f277605`).

- **CEF primeiro, medido**: pin **CEF
  `156.0.35+gee5e2fa+chromium-156.0.8078.149` linux64** (branch 8078
  Extended suportado; índice de 2026-12-14). Tarball standard de
  537.910.176 B baixado em 7,5 s, **SHA1 confere com o índice**; extraído
  3.425.251.001 B / 1.326 arquivos (~3,2 GiB); `Release/libcef.so` de
  1.480.954.232 B **not-stripped com debug_info**; Release+Resources
  1.586.704.588 B.
- O wrapper fino `libcef_dll_wrapper` compilou **179/179 fontes em 19,0 s**
  (manual, `g++ -O1 -std=c++20 -DWRAPPING_CEF_SHARED`, 8 workers; archive
  7.042.306 B) — o host C++ não precisa compilar o Chromium.
- **Não medido**: nenhum binário CEF foi executado (sem RSS/contextos/
  proxy-407/DevTools-AX/`OnPaint`/tells windowless de runtime — só
  headers/docs pinados); build CMake `cefsimple`/`cefclient` **não medido**
  (host sem cmake/ninja/pkg-config/libgtk-3-dev); nenhum checkout/build
  Chromium tentado; sem número stripped de `libcef.so` e sem FTE CEF.
  O download foi conferido só por SHA1 do índice, **sem assinatura**
  verificada (supply-chain a tratar no pin de produção).
- Proxy CEF é **global por processo** (command-line): egresso distinto
  por Raptor exigiria 1 processo CEF/Raptor ou roteamento próprio — a
  provar no spike de runtime especificado em ENGINE-EVAL §8.
- **Recomendação da lane**: não construir fork Chromium `//content` agora
  (regra do ROADMAP P6-02: «CEF resolve 80% → não construir»); manter
  CDP/headless em produção (Fases 1–5); `CefEngine` (processo C++ separado,
  IPC) como segundo backend atrás de `trait Engine` e `ContentEngine`
  apenas como stub/gatilho futuro. (Atualizado pela `p6-05b`, §6: o
  `ContentEngine` saiu do stub para um host por protocolo JSONL provado
  contra um **double** — backend CEF/Chromium real segue não medido.)

> **Atenção à letra do §12-6:** o critério diz «CEF avaliado e
> **preterido** com números». O que foi medido é «CEF avaliado com números
> e **recomendado**». Pela letra, o item **não** se cumpre; fingir
> «preterido» seria desonesto. Cabe ao operador/orquestrador registrar a
> interpretação (intenção cumprida ao adotar CEF) ou emendar o critério —
> ver §7.

## 4. P6-04 — scaffold `engine/**` + bridge `cxx` hello-world (sem Chromium)

Lane `p6-04-scaffold`, commit `f0bcc4a`, merge `d79c0e4`; só `engine/**`
(21 arquivos), sem tocar crates das Fases 1–5 nem o workspace Cargo raiz.

- **Bridge bidirecional hello-world compilou e passou 5/5 testes**
  (`cargo test` do crate standalone `engine/rust/rowser-ffi`:
  `rust_calls_cpp_greeting`, `rust_calls_cpp_add`, `cpp_calls_rust_echo`,
  `cpp_calls_rust_sum`, `rust_direct_echo_and_sum`): Rust→C++
  (`ffi::cpp_greeting`/`cpp_add` sobre `rowser::core`) e C++→Rust
  (`extern "Rust"` `rust_echo`/`rust_sum`), com `#[namespace="ffi"]`.
  `unsafe` só no bloco `unsafe extern "C++"` de `lib.rs` com safety
  comment; `cargo fmt` e `cargo clippy -D warnings` do crate standalone = 0;
  scan `unwrap()/expect(/todo!/unimplemented!/#[allow]` em
  `src|tests|build.rs` = 0 hits. Core C++ (`engine/core`) passou no check
  standalone g++ (`hello_check: PASS`) e via CMake extraído em `/tmp`
  (`ctest 1/1 Passed`).
- **Nenhum checkout/build do Chromium foi executado — inviável neste
  host/sessão**: sem `depot_tools`/`gn`/`clang`/`cmake`/`ninja` no host
  (só `g++ 12.2`), sob **load 25–31** em container compartilhado e timebox
  de lane; o custo real citado no ROADMAP P6-04 é checkout **≥100 GB**
  (≥200 GB livres recomendados no script) e build 45–120 min. O scratch
  `/tmp/opencode/p6-04-chromium/` ficou vazio de propósito; nenhum número
  de build Chromium foi fabricado. Scripts `fetch-chromium.sh`,
  `build-gn.sh`, `build-cef.sh`, `build-cmake.sh` e `check-feasibility.sh`
  falham alto sem pré-requisitos (127/2/127 nos negativos), nada inventado.
- **Caminhos preparados, sem pré-decidir**: Path A `//content`
  (`BUILD.gn`/`core/BUILD.gn` prontos para `gn gen` numa árvore
  provisionada — **nunca** passaram por `gn gen`; gtest real não rodado,
  a validação foi `hello_check` g++/CMake com as mesmas asserções) e
  **Path B CEF** (esqueleto `build-cef.sh` exigindo `CEF_ROOT`
  pré-compilado; é o caminho recomendado pelo P6-02/ENGINE-EVAL). A
  superfície `engine/core` + `rust/rowser-ffi` é compartilhada; só o
  `cpp/` mudaria para CEF. A bridge é propositalmente mínima
  (`&str`/`String`/`i32`): tipos `//content` reais, ownership/threads e a
  ligacão ao trait são escopo da `p6-05b`.

## 5. P6-05 — `trait Engine` + `CdpEngine` + seam `ContentEngine` (17 testes)

Lane `p6-05-engine-trait`, commit `e3f16ad`, merge `8b14bf0`; crate novo
`rust/crates/rowser-engine/**` (+13 linhas em `rust/Cargo.lock`, só o pacote
novo; nenhuma lib externa nova). F/G1 do crate e `cargo check --workspace`
EXIT 0; **17 passed / 0 failed / 0 ignored** (gate da lane, Chrome pinado,
`--test-threads=1`).

- **`Engine` = um Raptor** (contexto isolado) e seus tabs: `kind`,
  `availability`, `open_tab`, `attach_tab`, `tabs`, `close_tab`,
  `shutdown`. **`TabSession`**: `navigate` (commit + `readyState complete`,
  timeout tipado 30 s), `act` (`Fill`/`Click` fechados), `read`
  (`Url`/`Title`/`Text`), `ax_snapshot`, `capture` via `CaptureSeam`
  (console/network + screencast nativo quando o driver tem). Política
  semântica (read-only/allowlist/lease) continua no `GuardedTabDriver` do
  control plane — o engine conduz a sessão crua que recebe.
- **`CdpEngine`**: adapter puro sobre `browse-cdp`/`browse-core`
  (`launch_raptor(FlankConfig)`, `attach(Arc<dyn BrowserDriver>)`, cleanup
  do target se o attach falhar, `quit()` idempotente). É o caminho atual
  atrás da trait, sem mudar comportamento das Fases 1–5.
- **`ContentEngine` = seam fail-closed nesta Wave 1** (superado pela
  `p6-05b`, §6): implementa `Engine` delegando a `ContentBackend`, mas
  `linked_backend()` devolve `None` (sem `cxx`/FFI linkado), então
  `ContentEngine::launch` falha fechado com
  `EngineError::Unavailable { kind: Content, .. }` citando
  `p6-05b-content-engine`. `with_backend(...)` permite backend instalado
  (Wave 2 ou double de teste; a suíte usa `MemoryBackend`). A Wave 2
  substituiu esse `linked_backend()` por `HostBackend` sobre processo host
  separado (§6) — `launch()` sem host continua fail-closed.
- **Conformidade medida**: a mesma suíte (`conformance::run_*`) roda contra
  `MemoryEngine` (2 testes) e contra `CdpEngine` real em Chrome (4 testes:
  operações essenciais, isolamento de storage por Raptor 1×1, **rollback**
  e capture seam). Seleção/rollback: 5 testes nomeados, entre eles
  `rollback_from_content_selection_restores_the_cdp_path`,
  `rollback_selects_cdp_and_runs_without_content_residue`,
  `content_selection_fails_closed_without_a_bridge` e
  `the_default_selection_is_the_current_cdp_path`. AX do boundary: parser
  próprio com caps `MAX_AX_NODES=20_000`/`MAX_AX_BYTES=2_000_000`
  fail-closed e **nunca lê o campo `value`** (teste nomeado) — mas é o
  mínimo honesto (role/name/state/backend id), não o formatador completo
  do relay (`compact`/`aria`/`ax`, bounds, tokens), que segue em
  `browse-relay/src/rowse.rs`.
- **Restrições preservadas**: `#![deny(unsafe_code)]`, sem `cxx`/FFI
  linkado, sem `unwrap`/`expect`/`todo!`/`unimplemented!`/`#[allow]` novos
  em produção, protocolo v3 e superfície MCP intocados (nenhum arquivo de
  tool/relay editado nesta lane; as contagens 35/36 OFF e 46/47 ON **não**
  foram re-medidas aqui — o gate final da fase as re-mede). Default
  `EngineConfig` = `Cdp`; `rollback()` volta para `Cdp` mantendo
  `RaptorSettings`.

## 6. P6-05b — ContentEngine sobre host process (paridade de contrato, sem browser real)

Lane `p6-05b-content-engine`, commit `46f4406`, merge `2716885` em
`rowser-integration`; só `rust/crates/rowser-engine/**` (+ nenhum diff em
`rust/Cargo.lock`). Gates da lane: F 0; G1 clippy do crate `-D warnings` 0 e
`cargo check --workspace` 0; **T 26 passed / 0 failed / 0 ignored**
(`rowser-engine`: lib 6, `conformance_cdp` 4 — Chrome real, sem skip com o
Chrome pinado —, `conformance_memory` 2, **`content_host` 9**, `selection`
5; `host_double` harness=false sem testes; doc-tests 0). A bridge `cxx` de
P6-04 foi **re-medida standalone 5/5** neste worktree (`ffi-bridge-test.log`)
e **não** ligada ao workspace: `grep cxx rust/Cargo.lock` = 0, nenhuma
dependência nova, fases 1–5 intocadas, `#![deny(unsafe_code)]` mantido.

- **Backend host separado, protocolo JSONL fechado (novo
  `src/content_host.rs`):** `ContentEngine` agora dirige um **host process**
  via stdin/stdout (`HostBackend`/`HostConfig { program, args,
  request_timeout }`, timeout default 30 s; spawn + handshake
  `Hello{protocol}` com `HOST_PROTOCOL_VERSION = 1`, `kill_on_drop`).
  `HostOp` fechado: `Hello/OpenTab/AttachTab/Tabs/CloseTab/Navigate/Act/
  Read/AxSnapshot/Shutdown`, com `HostFrame`/`HostResult`/`HostError`
  tipados mapeados para o conjunto fechado `EngineError` (sem payload cru,
  sem valor de página). `EngineConfig { kind, raptor, content_host }` +
  `content_with_host(host)`; `ContentEngine::launch_with_host(settings,
  host)`; `launch()` sem host = fail-closed (`CONTENT_HOST_NOT_CONFIGURED`,
  `Unavailable { kind: Content, .. }`) — nunca fallback silencioso para CDP.
- **Paridade provada = contrato de fronteira contra um host double**, e
  deve ser lida exatamente assim: a mesma suíte
  (`conformance::run_essential_operations`/`run_raptor_isolation`) passa nos
  dois backends com a **lista ordenada de checks idêntica** (teste nomeado
  `content_host_and_cdp_engines_pass_the_same_essential_operations` —
  Chrome real do lado CDP, processo+protocolo reais do lado content).
  Do lado do double (`tests/host_double.rs`, modelo de página **em
  memória, não é browser**): `navigate`/`read`/`act`/`ax_snapshot` são
  semântica do double (AX com invariantes checados, canário trivial);
  `open_tab`/`tabs`/`attach_tab`/close/shutdown e o isolamento de Raptor
  (2 processos host, storage 1×1) são reais no nível do processo.
  **`CaptureSeam` ausente** no host (`capture() = None`): sem console/
  network/screencast, sem screenshot por tab e sem política no protocolo
  (a política segue no `GuardedTabDriver`, como no P6-05).
- **Rollback provado com tripwire + Chrome real:**
  `rollback_from_content_selection_restores_the_cdp_path` (rollback mantém
  `raptor`, `kind: Cdp` e **zera `content_host: None`** —
  `EngineConfig::rollback()` em `src/engine.rs:106-108`) e
  `rollback_selects_cdp_and_runs_without_content_residue`
  (`conformance_cdp`, Chrome real): o host tripwire
  (`/bin/sh -c 'touch <marker>'`) roda e falha fechado na seleção content
  (marker existe, controle positivo) e **não** roda depois do rollback
  (conformidade CDP completa passa, marker ausente, sem resíduo). Falhas
  fechadas nomeadas: `a_content_selection_without_a_host_fails_closed`,
  `a_missing_host_binary_fails_closed`,
  `a_host_that_breaks_the_protocol_fails_the_handshake` (→ `Malformed`),
  `a_host_that_exits_is_a_typed_error`, `shutdown_reaps_the_host_and_is_idempotent`.
- **O que explicitamente NÃO foi medido (não afirmar):** nenhum host
  CEF/Chromium/`//content` real foi construído ou executado, e a bridge
  `cxx` hello-world **não** está ligada ao `ContentEngine` (fronteira
  exata: `ContentEngine → HostBackend → processo host` por stdio JSONL; o
  host C++ futuro é quem pode usar o bridge internamente). Sem runtime
  CEF, sem renderização/JS/AX de browser real do lado content, sem
  tells/RSS do host, sem paridade de comportamento de browser — a
  paridade é de **contrato de fronteira** (mesmas operações tipadas
  completam o mesmo cenário), não de browser.
- **Gaps da lane:** `availability()` é o último estado conhecido (host morto
  ainda aparece `Ready` até a próxima op falhar); o host é executável local
  confiável (a fronteira não autentica nada — não é sandbox entre
  processos); `RaptorSettings` (executable/viewport) não têm equivalente no
  host (o host decide o próprio contexto); timeouts de 30 s/request podem
  ser curtos para páginas lentas num host real; o teste de paridade usa o
  skip documentado sem Chrome (no gate rodou com o Chrome pinado).
  Próximo passo da lane: implementar `HostOp` num host C++ real
  (CEF/bridge por processo, ENGINE-EVAL §4–§8) e rodar esta mesma suíte
  contra ele medindo RSS/tells/off-screen.

## 7. Avaliação honesta do §12-6 (item a item)

Critério ([`ROADMAP.md`](ROADMAP.md) §12, fase 6): «3 gatilhos do
`ARCHITECTURE.md` §4 satisfeitos e assinados; CEF avaliado e preterido com
números; bridge mínima compila; `ContentEngine` com paridade de
conformidade; rollback para `CdpEngine` provado».

| Item §12-6 | Estado medido (2026-12-15) |
|---|---|
| **3 gatilhos §4 satisfeitos e assinados** | **Não fechado.** (1) Requisito de produção impossível via CDP/headless após ≥1 ciclo tentado com evidência: **não provado** — nenhuma lane mediu um requisito impossível no caminho CDP atual. (2) Impacto medido: **40,1% bloqueado** medido no corpus (§2), mas a atribuição «por tells CDP/headless» **não provada** (mesmos tells em 100% das sessões, egresso único); **>100 Raptors/host não demonstrado** (teto prático de pids ~6/teto seguro 4; por memória 22–81). (3) ≥1 senior C++/Chromium + build/QA por ≥2 trimestres aprovados: **sem evidência** nas lanes (a diretiva P6-03 é o go para executar a fase, não evidência de staffing). P6-03 registrado ≠ gatilhos satisfeitos/assinados; aceite formal = operador. |
| **CEF avaliado e preterido com números** | **Avaliado com números: sim. Preterido: não** — CEF foi **recomendado** (§3). Pela letra do critério, o item não se cumpre; é preciso registrar a interpretação (adotar CEF cumpre a intenção) ou emendar o critério. Não declarar «preterido» sem evidência de runtime. |
| **Bridge mínima compila** | **Parcial, honesto:** a bridge `cxx` bidirecional hello-world de P6-04 compilou e passou 5/5 standalone (§4, `engine/rust/rowser-ffi`; re-medida 5/5 pela `p6-05b`, **sem** ligar ao workspace — `cargo.lock` sem `cxx`, fases 1–5 intocadas). **Não** compilou dentro de uma árvore Chromium nem num host CEF real: sem checkout/`gn gen`/gtest real (inviável no host) e nenhum binário C++ de host construído/rodado (§6). O wrapper CEF medido pelo P6-02 (179/179, 19,0 s) também não conta como bridge Rowser. |
| **`ContentEngine` com paridade de conformidade** | **Parcial — paridade de contrato, não de browser.** Com a `p6-05b` (§6): a mesma suíte de conformidade passa em `CdpEngine` (Chrome real) e em `ContentEngine` sobre `HostBackend`, com checks idênticos (26 testes no crate) — mas o lado content é um **host double em memória** (semântica de página do double; `capture() = None`). **Não** há paridade medida com host CEF/Chromium real (renderização/JS/AX reais, RSS/tells não medidos). Não declarar o item fechado como paridade de backend real. |
| **Rollback para `CdpEngine` provado** | **Provado no escopo medido:** default `Cdp`; `EngineConfig::rollback()` zera `content_host` e mantém `raptor` (`engine.rs:106-108`); tripwire de processo + Chrome real provam seleção content → rollback → conformidade CDP completa sem resíduo (§6). Ressalva: o host exercitado é o double/tripwire — rollback a partir de um host CEF/Chromium real segue sem medição, junto com o item acima. |

**Conclusão:** com a Wave 1 (`b6398f3`) e a `p6-05b` (`46f4406`, integrada
@ `2716885`) medidas, **o §12-6 continua não fechado** e a Fase 6 **não**
está declarada fechada: os 3 gatilhos seguem sem evidência completa
(gatilho 2 indefinido sem atribuição a tells), o CEF foi recomendado e não
preterido, a bridge é hello-world standalone sem host real, e a paridade/
o rollback valem para o contrato sobre o double — não para um backend
CEF/Chromium real. O desfecho honesto é `PHASE-6-CONTINUE.md` com todos
os gaps acima (o orquestrador escreve); `PHASE-7-HANDOFF.md` só cabe se
todos os critérios técnicos forem medidos (aceite formal continua sendo
do operador). Fase 7/UI não iniciam sem decisão. Nenhuma promessa de
`//content`/CEF sem evidência (regra C9): hoje `//content` não foi
construído, o CEF não rodou e nenhum host C++ foi construído — o que
existe é scaffold hello-world, CEF prebuilt medido sem runtime, a
fronteira do trait com `CdpEngine` real e o `ContentEngine` sobre o
protocolo host com double de teste.

## 8. Superfície, segurança e contagens (o que P6 não mudou)

- **Nenhuma tool MCP nova** nas lanes Wave 1/`p6-05b` e nenhuma edição em
  relay/page/capture/script: contagens **35/36 OFF e 46/47 ON intactas**
  por construção (a re-medição é do gate final da fase; as lanes P6-05/
  `p6-05b` declaram explicitamente não tê-las re-medido). Protocolo v3
  intacto.
- Fases 1–5 **não acopladas ao `cxx`**: `rowser-engine` não linka FFI
  (Wave 1 e `p6-05b`; `Cargo.lock` sem `cxx`, bridge segue standalone em
  `engine/rust/rowser-ffi`); o `unsafe` novo vive só no scaffold
  `rowser-ffi` de P6-04, com safety comment. `ContentEngine::launch` sem
  host falha fechado e a seleção content nunca cai para CDP em silêncio —
  rollback só pela config explícita (§6).
- Sem segredo/PII nas lanes: corpus público sem login e sem resolver
  captcha; CEF baixado de CDN público só com SHA1 conferido (sem
  assinatura); nenhum relay vivo, browser do operador ou OpenBao tocado.

## 9. Evidência e SHAs

| Lane | Commit local | Merge na integração | Artefato principal |
|---|---|---|---|
| `p6-01-tells` | `229ff04` | `b6398f3` | `browse-cdp/tests/detection_matrix.rs` + [`P6-01-CORPUS.md`](P6-01-CORPUS.md) |
| `p6-02-engine-eval` | `fa6a375` | `f277605` | [`ENGINE-EVAL.md`](ENGINE-EVAL.md) (+ medições CEF em `/tmp/opencode/p6-02-cef/`) |
| `p6-04-scaffold` | `f0bcc4a` | `d79c0e4` | `engine/**` (scaffold + bridge hello-world 5/5) |
| `p6-05-engine-trait` | `e3f16ad` | `8b14bf0` | `rust/crates/rowser-engine/**` (trait + `CdpEngine` + seam, 17 testes) |
| `p6-05b-content-engine` | `46f4406` | `2716885` | `rust/crates/rowser-engine/src/content_host.rs` + `tests/content_host.rs` (9) + `host_double` — host JSONL, paridade de contrato ×`CdpEngine`, rollback com tripwire (crate 26 testes; §6) |

Integração pós-Wave 1 em `rowser-integration`: `53662fb` (merge desta
consolidação Wave 1, `113c1f8`) → `2716885` (merge `p6-05b`). Base da
Wave 1: `c08f003` (docs finais da Fase 5; código/gate da Fase 5 @
`071aa87`). Logs das lanes em `/tmp/opencode/<lane>-logs/` (descritos nos
relatórios de lane). Relacionados: [`ARCHITECTURE.md`](ARCHITECTURE.md) §4,
[`ROADMAP.md`](ROADMAP.md) §9/§12, [`RUST-ENGINES.md`](RUST-ENGINES.md),
[`P6-01-HEADLESS-TELLS.md`](P6-01-HEADLESS-TELLS.md) (baseline de 1 host),
[`CDP-LIMITS.md`](CDP-LIMITS.md), [`PF-P0-BASELINE.md`](PF-P0-BASELINE.md).
