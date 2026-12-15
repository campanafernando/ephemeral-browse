# Rowser — Arquitetura (Fase 0 e desenho das fases 1–6)

> Estado medido: fork `ephemeral-browse` @ `5d70108` (upstream `anomalyco/browse` v0.4.0 mergeado),
> branch de trabalho `rowser-phase0`, versão `0.4.0`. Documento em PT-BR; identificadores e código
> em inglês. Fonte de verdade do código atual: `rust/crates/*`.
>
> **Atualização integração (2026-12-15, `rowser-integration` @ `82efabb`):** sobre a base
> acima entraram os protótipos das fases 1–5 e uma **integração em andamento atrás de flag**
> (`OPENCODE_BROWSER_ROWSER_TOOLS=1`, default OFF): driver browser-level de Raptor
> (`1defce1`), tools Rowser no relay (`8530ab0`), delegação de `protocol_send` no
> `GuardedTabDriver` (`efddb6c`), `vault_totp` da página (`27b14f6`), Flank hardening
> (`401b889`), E2E real Chrome com o fix do `ax_snapshot` (`2099625`, `c523906`),
> guarda P0-R3 do `execute` (`8c63bdb`), crates `rowser-raptor` (`571385d`) e
> `rowser-pack` (`1cce7ff`), limites CDP medidos P1-11 (`a145376`, ver
> [`CDP-LIMITS.md`](CDP-LIMITS.md)), launch tipado + Flank geo P1-08/P1-10 (`38f9559`),
> `act` P3-07 (`0704832` + lease `48805e8`) e soak curto/failpoints P1-12 (`84c6133`). Fonte de
> verdade dessa integração: [`INTEGRATION.md`](INTEGRATION.md). Relay vivo, `opencode.json`,
> OpenBao e painel intocados.
>
> **Atualização HumanControl (2026-12-15, merge final `3cc43c1`):** o controle humano virou **ator nativo**
> do motor, por decisão do operador (`ADDENDUM-browser-x-brand.md` §7.2). O protótipo
> vive no crate `rust/crates/rowser-stream` mergeado na integração @ `3cc43c1`
> (`659309c`; era `86833c0` P1 sobre o P0 `1abf27f`, base `c523906`): `HumanControl`/`SessionLease`,
> `GatedTab`, WS v1, input CDP completo, token `rstr1`, E2E com 2 Raptors, pump de input
> coalescido com **p95 assertado ≤250 ms** (medido 54–71 ms), graça de desconexão
> (`human_disconnected`), arbitragem multi-operador (`busy`; resume substitui),
> pixel-crop (`register_tab_cropped` + `captureScreenshot clip`), `WebhookNotifier` e
> CLI/`contract_json`. **Sem deploy**; a tool `human_control` existe no relay atrás da flag
> Rowser (`browse-relay/src/human_control.rs`) e o default OFF preserva 35 tools/protocolo v3.
> Contrato de produto/UX em [`HUMAN-CONTROL.md`](HUMAN-CONTROL.md), pesquisa/ADRs em
> [`STREAM-RESEARCH.md`](STREAM-RESEARCH.md) e fase 7 em [`ROADMAP.md`](ROADMAP.md).

> **Atualização Fase 3 (2026-12-15, @ `803902f`):** Perception medida de ponta a ponta no
> relatório consolidado [`PERCEPTION.md`](PERCEPTION.md): corpus real de 12 páginas com
> mediana **92,30%** de redução de tokens em `o200k_base` (alvo provisório; erro do `chars/4`
> 42,88% no AX → LA-P1-03 disparado; [`PERCEPTION-TOKENS.md`](PERCEPTION-TOKENS.md)),
> round-trip **58/58 = 100%**, p95 de 5k nós **375 ms O2 / 613 ms debug**, caps
> `MAX_AX_NODES=20_000`/`MAX_AX_BYTES=2_000_000` com `ResourceExhausted`, `mode:"aria"`
> byte-idêntico ao `snapshot`, OOPIF como limitação medida e SoM sob demanda
> (`screenshot{som:true}`, B10 primeiro; [`SOM.md`](SOM.md)). Nada disso declara a Fase 3
> fechada formalmente nem abre P6-03. Superfície de produto visual (norte, não UI
> implementada): [`PRODUCT-VISUAL.md`](PRODUCT-VISUAL.md) e [`ROADMAP.md`](ROADMAP.md) §15.
>
> **Reaproveitamento das pesquisas (2026-12-15, @ `f70491e`):**
> [`RESEARCH-REUSE.md`](RESEARCH-REUSE.md) mapeia cada pesquisa (stream,
> style, engines, style-streaming, perf, LLM/agents) para Fase 1 residual,
> Fase 2 e Fase 3+/produto, com gatilhos e “não fazer” — sem decisão nova.
> Handoff primário da próxima sessão:
> `/var/tmp/fefo/ephemeral/rowser-20261215/PHASE-1-HANDOFF.md`
> (Fase 0 gaps → foco Fase 1 → responsabilidade Fase 2).
>
> **Pesquisa consolidada (2026-12-15):** [`RUST-ENGINES.md`](RUST-ENGINES.md) ·
> [`RUST-STYLE-STREAMING.md`](RUST-STYLE-STREAMING.md) ·
> [`RUST-PERF-LOWLEVEL.md`](RUST-PERF-LOWLEVEL.md) (perf/low-level; backlog `PF-*`) ·
> [`RUST-LLM-AGENTS.md`](RUST-LLM-AGENTS.md) (LLM/agents/MCP; backlog `LA-*`, spikes S1–S7) ·
> [`RESEARCH-SYNTHESIS.md`](RESEARCH-SYNTHESIS.md) (§1A pesquisas 5–6) ·
> [`RESEARCH-ACTIONS.md`](RESEARCH-ACTIONS.md). Decisão mantida: Chromium
> processo-por-Raptor até o gate P6-03; engines Rust só em spikes isolados;
> **@ `eee9661`:** LA-P0-01/02/04/05 aplicados/auditados/medidos (`c00ac0f`); PF-* nada aplicado; LA-P0-03 pendente. *(Superado em 2026-12-15: LA-P0-03 medido na Fase 3 — ver [`PERCEPTION.md`](PERCEPTION.md) e [`PERCEPTION-TOKENS.md`](PERCEPTION-TOKENS.md).)*
> **Backpressure do caminho CDP aplicado** (`f4312f1`): writer WS bounded
> (`OUTBOUND_QUEUE_CAPACITY=64`, timeout tipado), `WS_MAX_MESSAGE_SIZE=128 MiB`,
> screencast latest-only com fila bounded 2 + ack em task única (fila 64),
> broadcast 512/256, base64 >128 KiB via `spawn_blocking`, `StreamStats`
> (drops/Lagged contados). **Atualização gap-wave @ `4269f50` (`1f7f178`):**
> RA-STREAM-05 **parcial** (`browse-cdp` network bounded 512 + reserva terminal 64,
> console bounded 256 + reserva 1, drop counters; `browse-bidi/src/capture.rs` ainda
> unbounded, fora do escopo) e RA-STREAM-07 **aplicado** (`StreamMetrics`
> frames_sent/dropped_frames/coalesced_frames/status_dropped + status JSON aditivo +
> ack ADR-12 documentado).
> **P6-01 baseline aplicado** (`e87932d`, [`P6-01-HEADLESS-TELLS.md`](P6-01-HEADLESS-TELLS.md)):
> tells medidos em 1 host Chrome 159; mitigação não aplicada; corpus formal pendente.
>
> **Atualização Fase 6 (2026-12-15, Wave 1 integrada @ `b6398f3`):** diretiva do
> operador de ~21:25 UTC **registra o P6-03** (go para executar a Fase 6; não é
> aceite formal nem prova dos 3 gatilhos do §4). Medido: **P6-01** corpus de 216
> sessões com 40,1% bloqueado, mas atribuição a tells **não provada** e teto de
> pids ~6 Raptors (por memória 22–81) ([`P6-01-CORPUS.md`](P6-01-CORPUS.md));
> **P6-02** CEF prebuilt `156.0.35+…8078.149` medido (wrapper 179/179 em 19,0 s) e
> **recomendado, não preterido**, sem runtime executado
> ([`ENGINE-EVAL.md`](ENGINE-EVAL.md)); **P6-04** scaffold `engine/**` + bridge
> `cxx` hello-world 5/5 standalone, sem checkout/build Chromium (inviável no
> host), Path B CEF recomendado; **P6-05** crate `rowser-engine` com
> `trait Engine` + `CdpEngine` + seam `ContentEngine` fail-closed (17 testes,
> rollback no nível do trait). **Follow-up `p6-05b` (integrada @ `2716885`,
> commit `46f4406`):** `ContentEngine` dirige **host process separado** por
> JSONL fechado v1 (`HostBackend`; `EngineConfig.content_host`;
> `rollback()` zera o host) — crate **26 passed** (lib 6, `conformance_cdp`
> 4 Chrome real, `conformance_memory` 2, `content_host` 9, `selection` 5),
> com **paridade de contrato ×`CdpEngine` e rollback com tripwire provados
> sobre host double em memória** (sem `capture()`; bridge `cxx` re-medida
> 5/5 standalone, **não ligada** ao workspace). Sem host CEF/Chromium real
> medido. **§12-6 continua não fechado** — consolidação em
> [`P6-ENGINE.md`](P6-ENGINE.md) §6–§7.

## 1. O que existe hoje (não inventar beyond código)

`rowser` é um **control plane Rust** (crates `browse-*` + `rowser-vault`/`rowser-flare`) que
dirige navegadores:

| Crate | Papel |
|---|---|
| `browse-core` | Contratos puros: traits `BrowserDriver`/`TabDriver`/`CaptureDriver`, segredos + zeroize, origin/sha256, registry por aba. |
| `browse-cdp` | Cliente CDP: frames/OOPIF, eval, input, network, screencast, screenshot/PDF; `browser.rs`: driver browser-level de Raptor (`launch_raptor`/`FlankConfig`, processo-por-Raptor; `RaptorDriver::send_browser_command` raw browser-level, usado por `browser_context_lifecycle` — 100 create/dispose dentro do processo do Raptor, `ace2d10`). |
| `browse-bidi` | WebDriver BiDi (Firefox/Zen). |
| `browse-page` | 18 tools de página (+ `vault_totp` por `rowse_tools()` atrás da flag): snapshot, ações, emulate, challenge, hitl, fill_secret. |
| `browse-capture` | 11 tools: screenshot/diff, PDF, network/HAR, console, recording, extract, download/jobs. |
| `browse-relay` | Relay: WS da extensão (protocolo v3), tabs, handoff, lease, settings, guardrails, resolver de segredo. |
| `browse-script` | `execute` (QuickJS estilo Playwright). |
| `browse-conformance` | Sweep cross-driver CDP × BiDi. |
| `rowser-vault` | Lib offline: `SecretValue` (zeroize/redigido) + TOTP RFC 6238/4226 injetável; dependência do relay/página, usada por `vault_totp` atrás da flag. |
| `rowser-flare` | Lib: token HMAC single-use + ator de pausa por Raptor + `EventLog`/`PauseJournal`; o `request_flare` foi unificado ao `HumanControl` (`FlareActor`, `8304a9c`); transporte WebRTC/QUIC não wired. |
| `rowser-raptor` | Lib (P1-06): ator por Raptor — estados, `mpsc` limitado + `oneshot`, token de cancelamento pai→filho próprio, sem `Mutex`, pause/resume e `Failed`→reposicao via `attach`. Executor injetável; adaptador de driver real é P1-07/P1-08. |
| `rowser-pack` | Lib (P1-07/P1-13/P1-12): `PackLimits` + semáforos RAII, scheduler `JoinSet`, `Hunt` validate/barrier/`CollectAll`/`FailFast`/timeout/drain, telemetria metadata-only (só ids Swarm), failpoints/supervisor atrás da feature `fail`. A tool `hunt` (P1-09) está registrada atrás da flag sobre esta crate, com arg `supervise` (default `true`, só `CollectAll`; repõe ≤1× `driver_lost` — teste único `hunt_kill_supervisor`, `dd41727`). |
| `rowser-stream` | **Mergeado na integração @ `3cc43c1`** (era protótipo P0 `1abf27f` + evolução P1 `86833c0`): `HumanControl`/`SessionLease` nativo, token `rstr1` single-use, WS binário JPEG com ack, input CDP completo, `GatedTab`, pixel-crop, `WebhookNotifier` e audit só de metadados. Tool `human_control` no relay atrás da flag Rowser (`659309c`). |
| `rowser-engine` | **Novo na Fase 6 (P6-05 `e3f16ad`, merge `8b14bf0`; `p6-05b` `46f4406`, integrada @ `2716885`):** fronteira `trait Engine` (= um Raptor e seus tabs) com `CdpEngine` adapter sobre `browse-cdp`/`browse-core`, parser AX mínimo sem `value` (caps 20k/2M) e suíte de conformidade. O `ContentEngine` saiu do seam fail-closed da Wave 1 (17 testes) para dirigir um **host process separado** por JSONL fechado v1 (`HostBackend`/`HostConfig`; `EngineConfig.content_host`; `rollback()` zera o host) — **26 testes** no crate, com paridade de contrato ×`CdpEngine` e rollback com tripwire provados **sobre host double em memória** (sem `capture()`; sem host CEF/Chromium real). Default `Cdp`; fases 1–5 não acopladas ao `cxx` (sem `cxx` no `Cargo.lock`). Detalhe em [`P6-ENGINE.md`](P6-ENGINE.md) §5–§6. O scaffold C++ fica fora do workspace Rust em `engine/**` (P6-04). |
| `browse` (pacote `rowser`) | Binário CLI/MCP `rowser` (alias `ephemeral-browse`), setup, update, `mcp serve`/`serve`. |

Topologia atual:

```text
agent (MCP stdio) ──► rowser mcp (stdio) ──HTTP──► rowser serve (relay :19988)
                                                      │
                                   ┌──────────────────┴─────────────────┐
                                   ▼                                    ▼
                         extensão Chrome (protocol v3)          WebDriver BiDi
                         chrome.debugger por aba                  (Firefox/Zen)
                         (perfil único do usuário)                (processo por perfil)
```

- A extensão viva (0.3.1 no Chromium remoto) fala protocolo v3; pairing
  `opencode-browser-pairing-v3`, env `OPENCODE_BROWSER_*`, portas `19988` + fallback
  `19990–19997` e diretórios de estado permanecem intactos na Fase 0.
- **Não existe** embedder `//rowser`/`//content` construído, pool multi-contexto de Chromium,
  snapshot real de IndexedDB, SOCKS auth medido no driver, transporte WebRTC/QUIC,
  Chromium build, K8s/Terraform. **Existe scaffold fora da árvore Chromium**
  (`engine/**`, P6-04 `f0bcc4a`): `core/` C++ mínimo + bridge `cxx` hello-world
  bidirecional standalone 5/5 em `engine/rust/rowser-ffi` — sem checkout, sem
  `gn gen`, sem build Chromium (inviável no host da lane); e a fronteira Rust
  `rowser-engine` (P6-05/`p6-05b`) **sem** FFI linkado — o `ContentEngine`
  fala com o host por stdio JSONL, não por `cxx` no workspace. (Proxy auth HTTP 407 **existe** no driver via
  `flank.proxyRef`+`Fetch` pump, `a373bc7`.) **Existe
  parcial, atrás de flag (default OFF):** Raptor = processo Chromium headless próprio via
  `browse-cdp::browser::launch_raptor` (driver `driver:cdp:<raptor_id>` no relay, abas
  direct), 11 tools Rowser (10 do relay: `spawn_raptor`/`destroy_raptor`/`ax_snapshot`/`act`/
  `imprint_save`/`imprint_clone`/`request_flare`/`vault_fill`/`hunt`/`human_control`, +
  `vault_totp` da página), imprint cifrado (store atômico 0600 só com env key estável;
  cookies + local/sessionStorage, `PartialCapture` sem IndexedDB), `request_flare`
  unificado ao `HumanControl` (`FlareActor`, `8304a9c`) e as libs
  `rowser-raptor`/`rowser-pack` (ator + scheduler/Hunt;
  `hunt` v1 registrada sem `steps`/JS). A taxonomia Swarm continua
  alvo/camada semântica fora dessas crates.
- Segurança cega já existe e é preservada: `fill_secret` com capability HMAC v1, bind
  `ref/origin/tab/fh`, replay cache, lease opt-in, guardas de egresso e guarda de senha revelada
  (detalhes em [`SECURITY.md`](SECURITY.md)).

## 2. Gap honesto vs spec Gemini (6 pilares)

| Pilar Gemini | Existe hoje | Gap real | Fechar sem `//content` (fases 1–5) | Exige `//content` (fase 6) |
|---|---|---|---|---|
| 1 Process topology | Relay tokio + MCP; extensão no Chrome do usuário; BiDi direto (≤8 drivers) | Sem pool próprio, sem BrowserContext/StoragePartition, sem K8s/Terraform | Lançar pool Chromium headless via `browse-cdp` (`--user-data-dir` por identidade já testado) | Embedder `//content`, `NetworkContext`, UI thread própria |
| 2 Raptor isolation & Imprint | Abas no mesmo perfil via `chrome.debugger`; sem isolamento de cookie/storage | Sem Raptor isolado, sem snapshot/restore de estado | `Target.createBrowserContext` (ou processo por identidade), `Storage.*` + localStorage JS; IndexedDB dump custom/perfil | `StoragePartition`, CoW serialize/hydrate nativo |
| 3 Ponte C++↔Rust | Extensão protocolo v3 + WS; `browse-cdp`; `backendNodeId` só interno | Sem `cxx::bridge`/callbacks lock-free | Adaptadores CDP/BiDi; expor `backendNodeId` como ref estável no AX snapshot | Bridge bidirecional + callbacks nativos |
| 4 Percepção | `snapshot` DOM/aria compacto; `Accessibility.getFullAXTree` permitido mas não usado | Sem AXTree filtrada com bounds/IDs, sem SoM, sem medir tokens | Implementar `ax_snapshot` no `browse-page` via CDP AXTree + `DOM.getBoxModel` | `ui::AXTreeUpdate` filtrado em Rust in-process |
| 5 Vault zero-trust | `fill_secret`, capability HMAC, resolver HTTP/OpenBao, lease, zeroize no core | OTP IMAP/webhook entregues no crate (P5-07, mailbox real = `handoff`, sem wiring no Flare); TOTP atrás de flag (`vault_totp`); capability default off; injeção via CDP/JS | Resolver/capability atuais + `rowser-vault` com TOTP RFC 6238/OTP IMAP/webhook ([`OTP.md`](OTP.md)) | `RenderWidgetHost` canal nativo |
| 6 Flare | `handoff` por aba, `hitl` (rect/crop/click), `demonstrate`, stream + token single-use | Sem WebRTC/QUIC, sem `PausedForHuman`, sem túnel por Raptor | Pausa por aba/Raptor + transport atual; evoluir stream | Framebuffer/input E2E nativo |

## 3. Decisões já tomadas (não reabrir)

1. Fases 0–5 na base **CDP/extensão**; `//content` só na fase 6 com gatilho objetivo e 1,5–2 FTE C++.
2. Fase 0 = rename mínimo do CLI/pacote para `rowser` (crates `browse-*`, env, dirs, protocolo v3 e
   superfície MCP preservados), alias `ephemeral-browse`, updater isolado do upstream.
3. Fase 1 = `Target.createBrowserContext` + Flank (proxy por contexto; aceite obrigatório: egress IP
   distinto + auth 407; fallback = processo por identidade). Trilha 1a processo-por-identidade e 1b
   contextos densos no mesmo processo.
4. Imprint = cookies via `Storage.*` + localStorage via JS; IndexedDB via dump custom (ou
   user-data-dir dedicado). Não prometer CoW de partition sem fork.
5. Hospedagem futura: Hetzner CAX11 + CPX42 ≈ US$ 81/mês (control na CAX11, Rowser no CPX42);
   fallback exe.dev US$ 35–75 ou Netcup ≈ US$ 38. Railway será abandonado; nada novo no Railway.
6. Telegram sai de prioridade: `bot-gateway` congelado; não evoluir.
7. Relay vivo (`/root/.local/bin/ephemeral-browse`, porta 19988) e extensão não são tocados na Fase 0.
8. **Controle humano é ator nativo do motor** (decisão do operador, 2026-12-15, ADDENDUM §7.2):
   `HumanControl`/`SessionLease` no Raptor, `take_over`/`release` na API/UX, mesmo pipeline de
   render/viewport/input/Flank/BrowserContext/lease/pausa Flare; transporte (WS/WebRTC/pipe) é
   detalhe interno e nunca "stream de vídeo" na superfície. `captcha-drag` do mirror-forwarder é
   ponte temporária; `handoff` por aba é o fallback. **Flare Handoff/Human Relay é capacidade de
   produto de primeira classe (§7.1), não paliativo de ops.** Não reabrir sem decisão do operador.

## 4. Fases com critérios de aceite

Cada fase é shippable isoladamente e não quebra a produção anterior.

| Fase | Entrega | Base técnica | Critérios de aceite objetivos |
|---|---|---|---|
| **0** (feita nesta sessão) | `rowser` CLI/pacote; alias `ephemeral-browse`; marca/docs; updater isolado; contrato das 9 tools | Fork @ `5d70108` | `cargo test --workspace --locked -- --test-threads=1` verde com Chrome real; `cargo clippy --workspace --all-targets --locked -- -D warnings` = 0; `rowser --version` = `0.4.0`; `mcp`/`mcp serve`/`serve` inalterados; 35 tools MCP (pdf off) iguais; `rowser update` sem `OPENCODE_BROWSER_RELEASE_SERVICE` não faz rede; relay vivo mesmo pid/config; docs `ARCHITECTURE/MCP/SECURITY/BRAND/TOOLS`. |
| **1** | **Raptor** isolado + **Flank**: N contextos isolados via CDP `Target.createBrowserContext` e/ou processo Chromium headless por identidade; proxy/timezone/locale/viewport por Raptor | `browse-cdp` + pool de Chromium headless | 2 Raptors não compartilham cookies/localStorage/storage (teste real: cookie em A ausente em B); `proxyServer` por contexto (ou `--proxy-server` por processo no fallback 1a) com egress IP/IP distinto provado e auth 407 documentada; `spawn_raptor` e `hunt` (barreira) funcionando; nenhum teste toca relay vivo. |
| **2** | **Imprint**: snapshot/restore cifrado (age/NaCl) de cookies/localStorage/IndexedDB; clone entre Raptors | CDP `Storage.*`, JS por origem, dump custom/perfil | `imprint_save` grava só ciphertext + sha256; `imprint_clone` produz ≥2 Raptors logados e isolados entre si; nenhum segredo/token em texto claro no disco/log; `imprint_save`/`imprint_clone` com teste real. |
| **3** | **Perception**: `ax_snapshot` via `Accessibility.getFullAXTree` + `backendNodeId` + bounds; SoM sob demanda; medição de tokens | `browse-page` atual | redução ≥80% de tokens vs HTML cru no corpus de teste; refs `eN` estáveis enquanto o elemento existir; snapshot atual preservado byte-a-byte; OOPIF coberto ou limitação documentada. |
| **4** | **Flare**: HITL por Raptor (`PausedForHuman`), pausa só do tab/Raptor bloqueado; túnel efêmero single-use TTL (stream atual → WebRTC/QUIC depois) | `handoff` + `hitl` + `browser-stream` | irmãos do Pack continuam executando enquanto um Raptor está em Flare; túnel morre ao resolver/timeout; token single-use provado; `request_flare` entrega `{outcome}`; log sem segredo/código. |
| **5** | **Vault**: `rowser-vault` (resolver OpenBao + capability atuais), TOTP RFC 6238 e OTP IMAP/webhook antes do Flare; `zeroize` no Rust | resolver/capability atuais, OpenBao KV v2 | fill cego continua com capability/replay/lease; TOTP auto-resolve provado com vetor RFC 6238; segredo só em memória e zeroizado; nenhum valor em log/snapshot. |
| **6** (gatilho) | **Engine**: embedder `//content` + `cxx::bridge` só se necessário | Chromium fonte (+ CEF avaliado primeiro) | **Todos** os gatilhos: (1) requisito de produção impossível via CDP/headless após ≥1 ciclo tentado com evidência; (2) impacto medido (>30% sessões bloqueadas por tells CDP/headless ou >100 Raptors/host inatingível no orçamento); (3) ≥1 senior C++/Chromium + build/QA por ≥2 trimestres aprovados. Decisão operador. |

### Protótipo da fase 1 (branch `rowser-phase1`, commit `680b95d`)

Prova de conceito em `rust/crates/browse-cdp/tests/browser_context.rs` (2 testes, Chrome for Testing
159 via CDP direto, sem tocar relay/extensão/perfil do operador):

- `Target.createBrowserContext` ×2: `Storage.getCookies`, `document.cookie` e `localStorage` não
  vazam entre contextos; `Target.disposeBrowserContext` invalida o contexto.
- `proxyServer` por contexto roteia HTTP pelo proxy fixture (controle sem proxy = 0 requests);
  `Fetch.enable{handleAuthRequests:true}` + `Fetch.continueWithAuth{ProvideCredentials}` resolve
  `authRequired source=Proxy` (407 → 200).
- Não provado ainda: túnel HTTPS `CONNECT` com auth fim-a-fim, `proxyBypassList`, credenciais na
  URL/SOCKS, e se `chrome.debugger`/relay do usuário expõe `Target.createBrowserContext` (tratar
  como limite provável; pool headless próprio é a rota da fase 1).

### Fase 6 — estado medido dos gatilhos (2026-12-15, Wave 1 @ `b6398f3` + `p6-05b` @ `2716885`)

> **P6-03 registrado:** diretiva do operador de 2026-12-15 ~21:25 UTC para
> executar a Fase 6 com sessão top-level nova. Isto é o go registrado; **não**
> declara os gatilhos abaixo satisfeitos/assinados nem aceite formal
> (consolidação em [`P6-ENGINE.md`](P6-ENGINE.md) §1/§7):

| Gatilho (§4, fase 6) | Medido | Leitura honesta |
|---|---|---|
| (1) Requisito de produção impossível via CDP/headless após ≥1 ciclo tentado com evidência | Nenhuma lane mediu um requisito impossível no caminho CDP atual | **Não provado** |
| (2a) >30% das sessões bloqueadas **por tells** CDP/headless | Corpus de 216 sessões: **40,1% bloqueado** (121 ok × 81 blocked, 0 inconclusive); tells (`webdriver`, UA headless, tela 800×600, WebGL ausente) em 202/202, **iguais em ok e blocked**; egresso único, sem proxy limpo | Número excedido, **atribuição não provada ⇒ gatilho indefinido**, não satisfeito ([`P6-01-CORPUS.md`](P6-01-CORPUS.md)) |
| (2b) >100 Raptors/host inatingível no orçamento | Por memória: 22 (8 GB) / 81 (25% do disponível); teto prático do cgroup `pids.max=1000` compartilhado ~6, máximo seguro medido 4 (onda 8 estourou o cgroup) | **Não demonstrado** neste host |
| (3) ≥1 senior C++/Chromium + build/QA por ≥2 trimestres aprovados | Sem evidência nas lanes Wave 1 (a diretiva P6-03 é go para executar a fase, não evidência de staffing) | **Não evidenciado** — não inventar |

Fora dos gatilhos, o §12-6 também exige CEF/bridge/paridade/rollback
honestos: **CEF avaliado com números e recomendado, não preterido** (letra
do critério não cumprida; prebuilt `156.0.35+…8078.149` medido, wrapper
179/179 em 19,0 s, **nenhum binário CEF executado**); bridge `cxx`
hello-world **standalone 5/5** sem árvore Chromium (P6-04, re-medida 5/5
pela `p6-05b` **sem** ligar ao workspace, Path B CEF recomendado);
`ContentEngine` sobre **host process** por JSONL fechado v1 (`HostBackend`,
`p6-05b` `46f4406` @ `2716885`, crate **26 testes**) com **paridade de
contrato ×`CdpEngine` e rollback com tripwire+Chrome provados** — sobre
**host double em memória** (`capture()` ausente; AX/act/navegação do
double), **sem** host CEF/Chromium real medido (sem renderização/JS/RSS/
tells). Logo o §12-6 **continua não fechado** mesmo com a `p6-05b`; ver
tabela item a item em [`P6-ENGINE.md`](P6-ENGINE.md) §7. Nenhuma promessa
de `//content`/CEF sem evidência (C9).

## 5. Detalhamento das fases 1–5 (desenho)

### Fase 1 — Raptor + Flank
- **Trilha 1b (densa):** um Chromium headless pinado por host, `Target.createBrowserContext`
  (`proxyServer`, `proxyBypassList`) por Raptor, `Target.createTarget{browserContextId}` para abas,
  `Emulation.setTimezoneOverride/setLocaleOverride/setUserAgentOverride/setGeolocationOverride` por
  sessão. Risco: processo browser/net/renderer compartilhado (blast radius) — aceitável para
  isolamento lógico de cookies/storage.
- **Trilha 1a (forte):** um processo Chromium por identidade com `--user-data-dir` dedicado e
  `--proxy-server` global; destrava Imprint por cópia de perfil e isolamento real de processo.
- **Aceite obrigatório do proxy por contexto:** medir egress IP de dois contextos diferentes via
  endpoint público/local e provar auth 407 (proxy exige credencial; Chrome recusa credencial na
  URL — usar `Fetch`/`handleAuthRequests` ou proxy local). Bug histórico de `proxyServer` ignorado
  exige teste pinado na versão do Chrome. Fallback documentado: processo por identidade.
- **Porta CDP:** bind loopback/UDS + auth local obrigatórios; nunca exposta em rede.
- **Limites medidos (P1-11, [`CDP-LIMITS.md`](CDP-LIMITS.md)):** pela sessão de aba da
  extensão (`chrome.debugger`, Chrome 159), comandos browser-level
  (`Target.createBrowserContext`/`disposeBrowserContext`/`getBrowserContexts`/
  `getTargets`/`attachToTarget`) respondem `Not allowed` e
  `Emulation.setTimezoneOverride`/`setLocaleOverride` exigem trusted clients.
  Decisão medida: **manter processo-por-Raptor**; a extensão fica no escopo de aba
  (Page/Runtime/DOM/AX/Network/Fetch/Input/Storage.getCookies, Emulation sem
  TZ/locale) e o Raptor/browser-level cuida de contextos, proxy por contexto,
  TZ/locale, targets/sessões filhas e isolamento real.

### Fase 2 — Imprint
- Cookies: `Storage.getCookies({browserContextId})` / `Storage.setCookies`.
- localStorage/sessionStorage: dump/restore por origem via página/isolated world escopada.
- IndexedDB: não há snapshot transacional CDP; trilha 1a copia perfil parado; trilha 1b usa dump
  custom por origem (Iterar objectStores) ou aceita limitação documentada.
- Cifra antes de persistir (age ou NaCl/libsodium), chave fora do snapshot; incluir `sha256` do
  ciphertext e metadados mínimos (`entries`, `bytes`, `origins`) — nunca plaintext.
- Clone só a partir de `imprint_id` explícito (agente não herda Raptor de outra tarefa sem pedido).

### Protótipo da fase 2 (branch `rowser-phase2`, commit `83d8825`)

Prova de conceito em `rust/crates/browse-page/tests/imprint.rs` (517 linhas, 2 testes verdes +
clippy 0; `src/` intocado; Chrome real 159):

- Snapshot por `browserContextId`: `Storage.setCookies/getCookies` + `Runtime.evaluate` para
  `localStorage`/`sessionStorage`; envelope `{version, imprint_id, created_at, origins, entries,
  bytes, sha256, aad, ciphertext, nonce}` com ChaCha20-Poly1305, AAD `imprint_id|origin|version`,
  `sha256` do ciphertext.
- Clone/restore em 2 contextos (B e C) via `Storage.setCookies` antes da navegação + script de
  storage pós-navegação; B/C logados e isolados entre si; contexto pristine/default sem vazamento;
  fonte A inalterada.
- Cripto: chave errada/AAD adulterado/imprint_id adulterado/ciphertext adulterado falham; canary
  ausente do envelope em memória, stdout e disco (0 hits).
- Limites honestos: IndexedDB fora do protótipo; origem HTTP loopback; chave/nonce fixos de teste
  (sem RNG/rotação/OpenBao); 1 origem por envelope; chaves de cookie Secure/Partitioned não
  exercitadas.

### Protótipo da fase 3 (branch `rowser-phase3`, commit `ea7337c`)

Prova de conceito em `rust/crates/browse-page/tests/ax_tree.rs` (309 linhas, só teste, `src/`
intocado; 1 teste verde + clippy 0) com Chrome real 159 e fixture rica (form, senha, select,
checkbox/radio, botões, links, headings, tabela, lista, iframe, markup verboso):

- `Accessibility.getFullAXTree` + `DOM.getBoxModel`/`getContentQuads` por `backendNodeId` →
  outline compacto (290 nós brutos → 30 nós mantidos, 27 com bounds); refs `eN`; name/value
  truncados; campo `type=password` redigido (`value="[redacted]"`) com assert de sentinela.
- Tokens estimados (`ceil(chars/4)` dos dois lados): HTML 13.920 chars ≈ 3.480 vs outline 1.391
  chars ≈ 348 → **−90,0%** (assert ≥80%); JSON AX cru 122.186 bytes → −98,9%.
- Ação real por `backendNodeId` provada: click em botão (efeito `#status`) e foco/preenchimento
  de input com evento `input` conferido no DOM.
- Limites honestos: `getFullAXTree` da sessão principal não incluiu iframe/OOPIF
  (`--site-per-process`); outline é projeção interativa+headings (lossy); tokenizer é proxy.

### Fase 3 — Perception
- `Accessibility.getFullAXTree` + `DOM.describeNode`/`DOM.getBoxModel{backendNodeId}` para
  `backendNodeId`, role, name, value, state, bounds.
- Filtrar em Rust (ignorar nós invisíveis/genéricos/duplicados), mapear refs estáveis `eN`, SoM
  sob demanda (overlay/screenshot anotado só quando pedido). Medir tokens contra HTML cru e contra
  o snapshot atual; meta ≥80% de redução sem perda de ação.

### Fase 4 — Flare
- Estado `PausedForHuman` por Raptor, não por Pack; barreira/irmãos seguem.
- Reusar `handoff`/`hitl`/stream atual na primeira entrega; token single-use com TTL curto e
  destruição do túnel ao resolver/timeout; WebRTC/QUIC é evolução de transporte, não pré-requisito.
- Guardas: nunca capturar senha revelada; nunca logar código/captcha; output só `{outcome}`.

### Fase 5 — Vault
- Manter `vault://browser/<mídia>/<campo>`, capability HMAC v1 e paths OpenBao (`browser/*`,
  `pii/*`); `rowser-vault` encapsula resolver + capability + `zeroize`.
- TOTP RFC 6238 e OTP IMAP/webhook resolvidos **antes** de abrir Flare quando o site aceitar;
  segredo nunca sai do processo resolvedor.

### Protótipo da fase 5 (branch `rowser-phase5-totp`, commit `52631ed`)

Crate novo `rust/crates/rowser-vault` (787 linhas, 12 unit + 6 integration tests; clippy 0):

- `SecretValue` sem `Display`/`Serialize`, `Debug` redigido, `zeroize` no drop, `expose_secret`
  `pub(crate)`; Base32 RFC 4648 estrito sem padding opcional.
- TOTP RFC 6238/4226 com HMAC-SHA1/256/512, passo 30s, 6–8 dígitos, skew limitado, segredo mínimo
  16 bytes; clock injetado; `ReplayCache` em memória por step.
- Vetores oficiais RFC 6238 Apêndice B (T=59…20000000000) validados para SHA1/256/512; cross-check
  independente; skew ±1 ok/±2 falha.
- Limites: sem cliente OpenBao/relay ainda; replay cache não durável; HMAC/digests zeroizados, mas
  estado interno da crate hmac é library-owned; timing leak de step index no verify antecipado.

### Protótipo da fase 4 (branch `rowser-phase4`, commit `15fed49`)

Crate novo `rust/crates/rowser-flare` (1712 linhas; 25 testes passando, clippy 0, fmt 0):

- Token `flr1.<payload-b64url>.<mac-b64url>` com HMAC-SHA256 domain-separated; bind
  `(raptor_id, tab_id, origin, exp_unix, jti)`; TTL 1–300s (default 60s); verificação rejeita
  malformado/assinatura/bind/expirado/replay/cache cheio (fail-closed); bind errado não gasta jti;
  `FlareKey`/token com `zeroize`/Debug redigido; replay cache em memória com purge; RFC 4231
  vetores unitários.
- Ator Tokio por Raptor (`mpsc` limitado + `oneshot`; `watch` shutdown/exit) com estados
  `Ready/Busy/PausedForHuman/Failed/Closed`; `request_flare` devolve `FlareRequest` + `FlareAwait`;
  `resume`/`cancel`/timeout/drop resolvem; `Tunnel` RAII fecha em qualquer saída.
- Teste 3 Raptors (tempo virtual): A pausa em Flare, B/C completam 6 unidades antes do `Resumed`
  de A; A volta `Ready` só após resume; token de A verifica 1× e replay rejeita; cancelar A não
  cancela B/C.
- Limites: transporte WebRTC/QUIC/stream não implementado (guard RAII apenas); integração MCP/
  relay não wired; chave/rotação/OpenBao ficam para fase 5; TTL token × timeout humano
  independentes; replay cache em memória.

### Integração parcial atrás de flag (2026-12-15)

Fonte de verdade: [`INTEGRATION.md`](INTEGRATION.md). Resumo do estado real:

| Peça | Estado |
|---|---|
| Fase 0 | Feita: CLI/pacote `rowser`, updater isolado, docs; superfície default intacta (35 Labs off / 36 registradas) |
| Fase 1 (protótipo + integração) | Protótipo `browser_context.rs` provou isolamento/proxy/407; **integrado = processo-por-Raptor** (`launch_raptor` tipado `isolated_context_not_available`, endpoint loopback, perfil `0700`), sem pool `createBrowserContext` (P1-11 mediu `Not allowed` pela extensão — [`CDP-LIMITS.md`](CDP-LIMITS.md)); crates `rowser-raptor` (ator) e `rowser-pack` (scheduler/Hunt/telemetria) entregues e tool `hunt` P1-09 registrada atrás da flag (v1 sem `steps`/JS); Flank hardening + geo por Raptor + egress/bypass/WebRTC via tool provados em Chrome real ([`EGRESS-MEASUREMENTS.md`](EGRESS-MEASUREMENTS.md), `4287ddc`; **407 autenticado via tool FECHADO** HTTP+CONNECT, `a373bc7`/`eee9661`; 100 browser-contexts browser-level dentro do Raptor em `browser_context_lifecycle`, `ace2d10`); `hunt` com arg `supervise` (kill+supervisor em teste único, `dd41727`); soak 300 s + **1 h medido** flat (P1-12; §12 Fase 1 atendido tecnicamente @ `9bef366`) |
| Fase 2 (protótipo + integração) | Envelope ChaCha20-Poly1305/AAD/sha256 provado em protótipo; **integrado em memória**, cookies + local/sessionStorage, **sem IndexedDB** |
| Fase 3 (protótipo + integração) | AXTree provada em protótipo (−90% na fixture, `ea7337c`); **`ax_snapshot` integrado** (`compact`/`aria`/`ax`, sem `value` nem descendentes textuais de valor) e **`act` integrado** por `ref`/`backendNodeId` com recheck `DOM.describeNode` (sem CSS de nome/id, sem JS/`secret_ref`, texto nunca ecoado); OOPIF fora da sessão principal; E2E real cobre canário e ação. **§12-3 medido (2026-12-15):** corpus 12 páginas mediana 92,30% o200k (`2a20502`), round-trip 58/58 (`67d0eb5`), p95 5k 375 ms O2/613 ms debug + caps (`a269f65`), `mode:"aria"` byte-idêntico, OOPIF limitação medida, SoM `screenshot{som:true}` com B10 (`30a189a`) — consolidado em [`PERCEPTION.md`](PERCEPTION.md) |
| Fase 4 (protótipo + integração) | Crate `rowser-flare` provada (token + pausa 3-Raptors); **integrado @ `8304a9c`:** `request_flare` unificado ao `HumanControl` (`FlareActor`), auditoria integrada, reaper durável, B10 no stream e gate `protocol_send` no dispatch ([`FLARE-AUDIT-TUNNEL.md`](FLARE-AUDIT-TUNNEL.md) §8); **p4-core @ `00ddb3e`:** gate no driver/`check_lease` (`execute` aninhado), renovação single-use do token em `Paused` expirado (`view:"renewed"`/`token_renewed`) e reconciliação das trilhas; **p4-acceptance @ `b19010c`:** 4 testes formais do §12-4 (Hunt de 3 Chrome real, token replay/expirado/origem, túnel, auditoria) verdes. WebRTC/QUIC **não iniciado**; **fase não declarada fechada** (critérios medidos tecnicamente, aceite formal = operador) |
| Fase 5 (protótipo + integração) | Crate `rowser-vault` provada (vetores RFC 6238); integrada como lib; **`vault_fill` delega `fill_secret` (com `outputSchema` espelhado, LA-P0-01), `vault_totp` preenche código TOTP (6/30/SHA-1) e `flank.proxyRef` resolve credencial de proxy atrás da flag**; **p5-wiring @ `0c1df3b`:** `ScopedSecretRegistry` zeroize/quotas/formas/B10 vivo e `VaultAuditRecord` emitido no dispatch com ids/`tab_hash` sem valor; **p5-residual `eb72999`:** G1-a/b/c e G2-a/b/c fechados com limites (Raptor real/clear paths, `jti_hash`, proveniência, audit do `execute`, reason estrutural); **p5-otp `4bccc44`:** OTP IMAP/webhook crate-level (mailbox = `handoff`); **p5-openbao `1330317`:** `VaultUnavailable` ponta-a-ponta em fake (resolver opt-in). §12-5 medido tecnicamente com ressalvas, aceite formal = operador ([`VAULT-AUDIT.md`](VAULT-AUDIT.md)); fase **não** declarada fechada (P5-07 mailbox/P5-08 parked) |
| Fase 6 | **Ativa por diretiva registrada do operador (P6-03, 2026-12-15); Wave 1 @ `b6398f3` + `p6-05b` integrada @ `2716885`** — P6-01 corpus 216 sessões/40,1% bloqueado sem atribuição a tells provada e teto de pids ~6 (memória 22–81); P6-02 CEF prebuilt medido e **recomendado** (não preterido, sem runtime); P6-04 scaffold `engine/**` + bridge `cxx` hello-world 5/5 standalone **sem** build Chromium (re-medida 5/5 pela `p6-05b`, não ligada); P6-05 `trait Engine`+`CdpEngine`+seam (17 testes); **`p6-05b`**: `ContentEngine` sobre host process JSONL (`HostBackend`, crate 26 testes) com **paridade de contrato e rollback provados sobre host double** — sem host CEF/Chromium real. **§12-6 não fechado** (gatilhos 1/2/3 sem evidência completa) — ver [`P6-ENGINE.md`](P6-ENGINE.md) |

Evidência: `browse-cdp/tests/raptor.rs` (6 testes, Chrome real, nível driver) +
`browse-cdp/tests/flank_hardening.rs` (5 testes, Chrome real) +
`browse-relay/tests/rowse_tools.rs` (12 testes com fakes, sem Chrome) +
`browse-relay/tests/rowse_e2e.rs` (**E2E real via relay**, Chrome headless próprio) +
testes das crates `rowser-vault`/`rowser-flare`/`rowser-raptor`/`rowser-pack`
(comandos e limites em [`INTEGRATION.md`](INTEGRATION.md) §7–§8) e do
`browse-script --test execute_secret_guard` (P0-R3). Pendências que seguem abertas:
pool multi-contexto (descartado pela medição P1-11), IndexedDB real (hoje
`PartialCapture`), persistência de imprint **sem** env key, SOCKS5/Digest/NTLM auth
não medidos e egress público/DNS formal pendentes (407 HTTP+CONNECT via tool fechado —
[`EGRESS-MEASUREMENTS.md`](EGRESS-MEASUREMENTS.md)), OOPIF no Flank/AX, transporte de Flare (WebRTC/QUIC), RA-STREAM-05 restante (`browse-bidi/src/capture.rs` unbounded),
`execute` aninhado fora do gate de pausa humana (o gate `protocol_send` do dispatch foi fechado em
`8304a9c`; `GuardedTabDriver` do `browse-core` segue) e atribuição causal do corpus P6-01 (216 sessões medidas na Fase 6, sem atribuição a tells — [`P6-01-CORPUS.md`](P6-01-CORPUS.md)).
O gap **P0 do `execute` está fechado com qualificação** (P0-R3:
`eval`/`page.evaluate`/`locator.evaluate`/`query`/`$$eval`/`evaluateAll` recusados
em aba com segredo, antes do attach; ver [`SECURITY.md`](SECURITY.md)).

### HumanControl nativo — mergeado na integração @ `3cc43c1` (era protótipo P0/P1)

Implementa a decisão do operador (ADDENDUM §7.2): o controle humano é um ator
da **mesma** sessão/Raptor, não um canal paralelo. Crate `rust/crates/rowser-stream`
(≈5.1k linhas src+tests; P1 `86833c0` sobre o P0 `1abf27f`, base `c523906`; merge na integração `659309c`/`3cc43c1`) e a
tool `human_control` no relay (`browse-relay/src/human_control.rs`), atrás da flag
Rowser; com a flag OFF, 35 tools/protocolo v3 intactos. Contrato de produto:
[`HUMAN-CONTROL.md`](HUMAN-CONTROL.md); pesquisa/ADRs:
[`STREAM-RESEARCH.md`](STREAM-RESEARCH.md).

```text
Raptor (TabDriver, Flank, lease)
  └─ HumanControl  (1 por sessão; lease por raptor/tab/origin/challenge)
       ├─ HumanControl/state  → estados + StatusEvent(protocol:1) + AuditRecord
       ├─ TokenService        → rstr1 single-use, TTL, scope, replay, rate-limit
       ├─ StreamServer        → WS v1 loopback (auth/resume → frames + input)
       │    ├─ FrameHub       → screencast CDP (20 fps q70) + latest-only + ack window 8
       │    └─ TabInjector    → Input.dispatch* do MESMO driver (pointer/key/IME/touch/focus)
       ├─ ViewMapping         → crop → CSS → device (DPR/zoom só metadata)
       └─ GatedTab            → escrita do agente recusada durante o lease; leitura livre
```

| Módulo (`rust/crates/rowser-stream/src/`) | Papel |
|---|---|
| `state.rs` | `HumanControl`, `LeaseScope`/`LeaseView` (o `SessionLease` conceitual), `LeaseState`, `StatusEvent`, `AuditRecord`; broadcast de status; expiração por deadline |
| `token.rs` | `rstr1.<payload>.<mac>` HMAC-SHA256 domain-separated; bind `(raptor,tab,origin,challenge,kind,exp,jti)`; TTL 1–300 s; replay/revogação/rate-limit |
| `protocol.rs` | wire v1: `ClientMsg`, `FrameHeader`, framing `[u32 BE len][header][JPEG]` |
| `server.rs` | `StreamServer` loopback, auth/resume, frame pump, ack/credit, input pump coalescido, drag interpolado, arbitragem `busy`/`substituted`, crop; `StreamMetrics` (`frames_sent`/`dropped_frames`/`coalesced_frames`/`status_dropped`, RA-STREAM-07 `@1f7f178`) exposto em `metrics()` e no status JSON aditivo |
| `coords.rs` | `Crop`/`ViewMapping`, `client_to_css`/`css_to_device`, interpolação, `step_point` e janela de ack |
| `inject.rs` | `InputInjector`/`TabInjector`: pointer, teclado, texto, IME, touch/pinch, foco |
| `gate.rs` | `GatedTab`: `Refused("paused_for_human")` nas escritas semânticas do `TabDriver` |
| `notify.rs` | `HandoffEvent`/`HandoffNotifier` e `WebhookNotifier` (metadata, HMAC opcional) |
| `bin/rowse-stream.rs` | CLI `rowse-stream`: `--version`, `protocol` (`contract_json`), `states`, `--help` |

- **Estados:** `running → challenge_detected → handoff_requested → paused → human_active →
  verifying → resumed | failed | expired`; eventos `{"protocol":1,"type":"status",…}` com
  `challenge_id/raptor_id/tab_id/origin/state/at_unix/outcome?`; audit
  `{at_unix,challenge_id,raptor_id,tab_id,origin,event,outcome}` (cap 10k, em memória).
- **Credenciais:** token de takeover single-use + ticket de resume rotativo (só na resposta
  `auth_ok`), revogação por challenge em release/revoke/expire/fail, rate-limit > 5 falhas/10 s;
  cross-scope não gasta `jti`; servidor só autentica sessão registrada nele. No relay, o
  `human_control` nunca devolve o token: entrega out-of-band (`take_pending_token` ou webhook de
  metadata).
- **Desconexão/multi-operador (P1):** queda do controlador abre graça de 5 s; resume dentro dela
  continua `human_active`, sem resume → `failed/human_disconnected` + revogação + notifier. 2ª
  `auth` com controlador ativo → `busy` sem gastar token; `resume` substitui o controlador e a
  conexão antiga recebe `substituted`.
- **Transporte:** WS loopback `127.0.0.1:0`; primeiro frame auth/resume (timeout 5 s); frames
  binários com `seq`; `ack{seq}` com janela 8; fila 32 + `watch` latest-only → drop-not-block;
  input nunca espera frame. Close codes 44xx e WebRTC são P1.
- **Input/coords:** pointer down/move/up/cancel, wheel, teclado/texto, IME
  (`Input.imeSetComposition`), touch/pinch (`Input.dispatchTouchEvent`), foco
  (`Page.bringToFront`); drag interpola até 16 px/8 ms; cliente manda fração do crop (nunca DPR);
  servidor resolve `crop.origin + ratio·crop.size` em CSS px; device só metadata.
- **Crop:** `register_tab` serve o viewport cheio (screencast); `register_tab_cropped` usa
  `Page.captureScreenshot{clip}` no servidor com o mapeamento do crop. O piso de ~46 ms por
  captura **[E]** limita o crop a ~10–15 fps (poll): é best-effort, não vídeo contínuo.
- **Pausa:** `GatedTab` cobre a superfície semântica `TabDriver` (navigate/reload/pointer/key/
  insert_text/drag/emulate…) e é provado nos testes do crate; leituras passam. **Atualização
  p4-relay (`8304a9c`):** `GatedTab::protocol_send` agora checa o lease, o dispatch do relay
  recusa tools de página durante a pausa (allowlist mínima) e `protocol_driver` recusa o CDP cru
  de ax/act/imprint (`protocol_send_gate`); `destroy_raptor` cancela leases. **p4-core
  (`00ddb3e`):** `GuardedTabDriver::check_write`/`protocol_send` consultam
  `TabPolicy::check_paused` e `RelayBrowser::check_lease` aplica o gate ao `execute` aninhado
  (`nested_execute_gate`, Chrome real); `take_over` em `Paused` expirado renova o token
  single-use (supersede; OOB) e o terminal é reconciliado. **Limites restantes:** o `execute`
  real não é linkado nos testes do relay e `foreground`/`bringToFront` dentro de script não
  passam por `check_lease` (pré-existente, não dirige a página). `request_flare` foi unificado
  ao `HumanControl` (`FlareActor`, `8304a9c`), não é mais um token paralelo.
- **Evidência:** 18 unit + 8 `human_control` + 2 `e2e_slider` (Chrome headless real: slider com 2
  Raptors e crop regional) + 1 CLI, clippy 0. Primeiro frame ≈44 ms; **p95 input→paint assertado
  ≤250 ms**, medidos 54–71 ms em 3 rodadas (antes do pump: 337 ms). Pós-p4-core: `human_control`
  4, `protocol_send_gate` 1, `nested_execute_gate` 1, `flare_unified` 2, `durable_reaper` 2,
  `rowse_e2e` 1; `rowser-stream --lib` 21 e `rowser-flare` 46.
- **P1 restante:** WebRTC só com gatilho, gravação opt-in, detecção Arkose,
  OOPIF/captcha em iframe, durabilidade de token/lease/audit, a11y/UI mobile, IME real do SO e
  touch em device real. Backlog em [`ROADMAP.md`](ROADMAP.md) §14.

## 6. Operação, repositórios e gates

- **Repos:** `rowser` (engine/control plane/docs, público), `rowser-mcp` (fork renomeado),
  `ephemeral` (brand/docs). Gate G0: confirmar handle/visibilidade da org.
- **Deploy:** troca de binário em `/root/.local/bin/rowser` + `opencode.json` só em janela gated
  (G1/G2); não fazer na Fase 0. Automações (`browse-health-5m`, `browse-cleanup-15m`,
  `browse-relay-guard-5m`) continuam apontando para o binário vivo até o swap.
- **Observabilidade:** a telemetria da crate `rowser-pack` (P1-13) já emite só ids
  Swarm/outcome/duração (sem texto livre); falta ligá-la ao relay/auditoria de
  produção (`raptor_id/session_id/hunt_id/imprint_id`, nunca valor). Relay loga
  `tool.error|outcome|slow` sem ref por fill.
- **Infra futura:** Hetzner CAX11 + CPX42 (K3s/control + nó Rowser), migração em fases F0–F5 com
  rollback; nada novo em Railway. Detalhes em
  `ephemeral-opencode/docs/infra-hosting-research-2026-12-15.md`.

## 7. Decisão do operador (2026-12-15): HumanControl nativo e Human Relay

> **Decisão registrada; parte já entregue no protótipo.** O `rowser-stream` + a tool
> `human_control` (atrás da flag) implementam o núcleo do §7.2; o restante abaixo segue
> direção de arquitetura para a frente de stream/HITL. Addendum de origem: §7/§7.1/§7.2 do
> handoff `rowser-20261215` (`ADDENDUM-browser-x-brand.md`).

### 7.1 Ação humana é ator nativo do motor (§7.2 do addendum)

- Controle humano é **ator de primeira classe** no Raptor/sessão: `HumanControl`/
  `SessionLease` dentro do motor (browse-cdp/browse-core/rowser), com “assumir o controle”
  (take over) e “devolver o controle” (release).
- Usa o **mesmo pipeline** de renderização/viewport e de input do motor
  (pointer/keyboard/IME), o mesmo modelo de isolamento (BrowserContext/Flank) e a mesma
  pausa/Flare do Raptor; não é um canal paralelo de broadcast com semântica própria.
- O **transporte** (WebRTC/WS/pipe local/headless surface) é detalhe de implementação
  escolhido por latência/qualidade; nunca aparece como “stream de vídeo” na UX ou na API
  pública. A superfície para o humano é a mesma do browser Rowser (mesma aba/região/render),
  com input fluido nativo e retorno imediato ao agente ao soltar.
- Resolver CAPTCHA é apenas um caso de uso de “controle humano nativo”.
- O `captcha-drag` atual (mirror-forwarder + pointer events) é **ponte temporária** até a
  engine nativa estar pronta.
- Estado: crate `rowser-stream` **mergeada @ `3cc43c1`** e tool `human_control` no relay
  atrás da flag (`659309c`); sem deploy, sem tocar browser vivo/relay do operador.
  Limites honestos em [`HUMAN-CONTROL.md`](HUMAN-CONTROL.md) §13.

### 7.2 Human Relay é produto (§7.1 do addendum)

- Handoff de CAPTCHA/2FA/consentimento é capacidade de produto de primeira classe
  (**Flare Handoff / Human Relay**), não paliativo de ops.
- Requisitos mínimos: estados explícitos e observáveis (`running → challenge_detected →
  paused(handoff_requested) → human_active → verifying → resumed`, ou `failed/expired` com
  fallback); input fiel (pointer down/move/up, drag, wheel, teclado/IME, touch); frames
  drop-not-block com ack/backpressure e reconexão; escopo por Raptor/aba/origem com token
  single-use + TTL + capability; campos sensíveis mascarados; auditoria só de metadados;
  fallback para o `handoff` atual.
- Sem tocar as 35 tools/protocolo v3 default até a flag de ativação.
- **Norte visual desktop/web (2026-12-15):** [`PRODUCT-VISUAL.md`](PRODUCT-VISUAL.md) §8
  (console em 3 abas Hunt → Swarm Execution → Automated Packs; correções C9–C15: `//content`
  só na Fase 6 — P6-03 hoje registrado como diretiva, `//content` não construído e §12-6
  não fechado (C9, [`P6-ENGINE.md`](P6-ENGINE.md)), `PACK` × `HUNT`, `0 Flares`, 64 slots, domínio, Flank IDs e progresso
  agregado; wireframe `assets/product-visual-desktop-wireframe.svg`). Vault/Metrics ausentes
  no desktop = gap/decisão do operador; UI não implementada.
