# Rowser — Roadmap executável (fases 0–7)

> Derivado de: `ARCHITECTURE.md`, `MCP.md`, `SECURITY.md`, `TOOLS.md`, handoff
> `rowser-20261215` (contrato/decisões), `phase1-subagent-report.md`, `rust-research-report.md`,
> `SPEC-GEMINI.md`, pesquisa consolidada [`RUST-ENGINES.md`](RUST-ENGINES.md) /
> [`RUST-STYLE-STREAMING.md`](RUST-STYLE-STREAMING.md) /
> [`RUST-PERF-LOWLEVEL.md`](RUST-PERF-LOWLEVEL.md) / [`RUST-LLM-AGENTS.md`](RUST-LLM-AGENTS.md) /
> [`RESEARCH-SYNTHESIS.md`](RESEARCH-SYNTHESIS.md) / [`RESEARCH-ACTIONS.md`](RESEARCH-ACTIONS.md)
> (status aplicado medido) e baseline [`P6-01-HEADLESS-TELLS.md`](P6-01-HEADLESS-TELLS.md).
> Adendo de reuso por fase: [`RESEARCH-REUSE.md`](RESEARCH-REUSE.md).
> Próxima sessão (contrato): `/var/tmp/fefo/ephemeral/rowser-20261215/PHASE-1-HANDOFF.md`.
> Nada aqui foi inventado: cada tarefa tem origem num doc ou numa evidência medida.
> PT-BR; identificadores, paths e código em inglês. Sem segredo/PII. Sem commit.

## Status por fase

| Fase | Entrega | Status real | Evidência |
|---|---|---|---|
| 0 | CLI/pacote `rowser`, alias, marca/docs, updater isolado, contrato das 9 tools | **Feita em branch local; não declarada fechada** (P0-R1/R2 gates do operador parked) | Superfície default intacta: 35 tools MCP com Labs off / 36 registradas; P0-R3/P0-R4 core feitos; P0-R1 PR local pronto/parked (fmt FAIL 4713 hunks); P0-R2 org parked (nota `phase0-pr.md` no vault EPHEMERAL; `P0-R1-PR.md`/`P0-R2-GATE.md` no handoff) |
| 1 | Raptor isolado + Flank | **Feita atrás de flag (P1-06/07/08/09/10/11/12/13); critérios §12 medidos atendidos tecnicamente @ `9bef366`, com ressalvas/aceite formal do operador pendente (ver §12)** | **Processo Chromium por Raptor** (`launch_raptor` tipado `isolated_context_not_available`; pool `createBrowserContext` recusado pela extensão — P1-11; 100 browser-contexts browser-level dentro do processo do Raptor medidos, `ace2d10`). Crates `rowser-raptor`/`rowser-pack` + tool `hunt` P1-09 (`26b1b09`; `supervise` + kill real em teste único, `dd41727`) atrás da flag. Flank hardening (5 testes) + geo por Raptor + egress/bypass/WebRTC **via tool** em Chrome real ([`EGRESS-MEASUREMENTS.md`](EGRESS-MEASUREMENTS.md), `4287ddc`); **soak 1 h medido** (requested=3600s elapsed=3600,16957s hunts=485524 tasks=3884192 factory_calls_delta=3884192 RSS 5500→5108 kB delta -392 slope -0,1 kB/s allowed +8192 fds 10→10 threads 6→6 zombie_children 0→0; 7 passed/0 failed finished 3601,68s EXIT:0, `p1-soak-ext-3600s.log`); **407 autenticado via tool FECHADO** HTTP+CONNECT (`flank.proxyRef`+`Fetch`, `a373bc7`; limites cert TLS/capability-mint/SOCKS); egress público/STUN público/DNS leak formal **não medidos** (evidência local via tool) |
| 2 | Imprint cifrado + clone | **Critérios §12-2 medidos atendidos tecnicamente @ `3e09994`; aceite formal = operador (ressalvas em §12)** | crate `rowser-imprint` (45 testes) + relay wired: CHIPS/expiry loopback, isolated-world storage, escopo/caps `MAX_IMPRINT_BYTES`/`ResourceExhausted`, clone ≥2 Raptors isolados/fonte imutável, soak 100 clones RSS 29976→30320 kB (+1,1%) fds 15→15, gate final **1171/0/2** (`b5fc519`/`f0508b3`/`ad8a562`); IDB fechado pela cláusula **`PartialCapture` explícito** (IDB real não capturado); profile-copy P2-10 crate-only não wired; `expect` novo em `audit.rs:177` (corrigido na Fase 4 p4-relay `8304a9c`). Detalhe [`IMPRINT.md`](IMPRINT.md) §6–§7 |
| 3 | Percepção AX | **Critérios §12-3 medidos atendidos tecnicamente (2026-12-15); aceite formal = operador; ver §12** | `ax_snapshot` `compact`/`aria`/`ax` sem emitir `value` (nem descendentes textuais de valor) e `act` por `ref`/`backendNodeId` com recheck anti-TOCTOU; corpus 12 páginas reais mediana **92,30%** o200k (`2a20502`); round-trip **58/58=100%** (`67d0eb5`); p95 5k **375 ms O2 / 613 ms debug** (`a269f65`); caps `MAX_AX_NODES/BYTES` + `ResourceExhausted`; `mode:"aria"` byte-idêntico; OOPIF limitação medida; SoM sob demanda com B10 (`30a189a`). Detalhes em [`PERCEPTION.md`](PERCEPTION.md) |
| 4 | Flare HITL por Raptor | **Critérios §12-4 medidos tecnicamente com ressalvas (lanes p4-core/p4-acceptance); aceite formal = operador; não declarada fechada** | `rowser-flare` (túnel, audit, concorrência/TTL virtual) + relay: B10 no stream, `FlareActor` unificado, gate de dispatch, reaper durável (p4-relay `8304a9c`); **p4-core `00ddb3e`:** pausa fechada no `GuardedTabDriver::protocol_send`/`check_paused` e no `RelayBrowser::check_lease` do `execute` aninhado, renovação single-use do token em `Paused` expirado, reconciliação das trilhas; **p4-acceptance `b19010c`:** 4 testes §12-4 verdes (Hunt de 3 Chrome real, token replay/expirado/origem, túnel, auditoria). **Seguem:** `execute` real não linkado nos testes, `foreground`/`bringToFront`, chave/replay em memória, journal single-host, WebRTC/QUIC (só ADR-2) |
| 5 | Vault + TOTP | **Parcial atrás de flag; §12-5 medido tecnicamente com ressalvas (aceite formal = operador); OTP crate-level com mailbox parked; não declarada fechada** | `rowser-vault`: OpenBao KV2 + capability/lease/replay + fill cego (`2b6cc8f`) e vetores RFC 6238. Integrado: `vault_fill` delega a `fill_secret`; `vault_totp` preenche código TOTP (6/30/SHA-1, `27b14f6`) atrás da flag; `flank.proxyRef` entregue p/ proxy (`a373bc7`); `ScopedSecretRegistry` zeroize + `VaultAuditRecord` de campos fechados (`2f05c8d`/`11ab03b`) **plugados no caminho vivo** (`0c1df3b`) e residuais **G1-a/b/c + G2-a/b/c fechados com limites** (`eb72999`/`f800243`: Raptor real/clear paths, `jti_hash`, proveniência Swarm, audit do `execute` interno, `reason` estrutural) em [`VAULT-AUDIT.md`](VAULT-AUDIT.md); OTP IMAP/webhook entregue crate-level (`4bccc44`; mailbox real = `handoff` parked); OpenBao fora→`VaultUnavailable` ponta-a-ponta em fake (`1330317`/`8100619`, resolver opt-in); P5-08 fail-closed parked. Gate final @ `071aa87` (target `/tmp/opencode/target-final5`): F 0; G1 workspace 0; G2 workspace `--test-threads=1` Chrome pinado **1273 passed / 0 failed / 2 ignored** (97 binários + 14 doc-tests; +45 vs Fase 4); `cargo doc` 0 (13 warnings: 11 pré-existentes + 2 links privados novos em `browse-core`); scan segredo/PII 0 hits reais (§12) |
| 6 | Engine `//content` | **Ativa por diretiva registrada do operador (P6-03, 2026-12-15 ~21:25 UTC); Wave 1 @ `b6398f3` + `p6-05b` integrada @ `2716885`; §12-6 NÃO fechado; aceite formal = operador** | Diretiva registrada em `PHASE-6-HANDOFF.md` (go para executar a fase ≠ gatilhos satisfeitos): **P6-01 medido** — 216 sessões, 40,1% bloqueado, mas atribuição a tells **não provada**; capacidade limitada pelo cgroup de pids (~6; teto seguro 4; por memória 22–81) ([`P6-01-CORPUS.md`](P6-01-CORPUS.md), `229ff04`); **P6-02** — CEF prebuilt pinado `156.0.35+…8078.149` baixado/SHA1-conferido/medido (wrapper 179/179 em 19,0 s), **recomendado, não preterido**; nenhum binário CEF executado ([`ENGINE-EVAL.md`](ENGINE-EVAL.md), `fa6a375`); **P6-04** — scaffold `engine/**` + bridge `cxx` hello-world **5/5** standalone (re-medido 5/5 pela `p6-05b`, **não** ligado ao workspace), **sem** checkout/build Chromium (inviável no host: sem depot_tools/gn/clang, load 25–31); Path B CEF recomendado (`f0bcc4a`); **P6-05** — `trait Engine` + `CdpEngine` + seam `ContentEngine` fail-closed, **17 testes** (`e3f16ad`); **`p6-05b`** — `ContentEngine` sobre **host process** (protocolo JSONL fechado v1, `HostBackend`), **26 testes** no crate (`content_host` 9), **paridade de contrato ×`CdpEngine` e rollback com tripwire+Chrome provados — sobre host double em memória, sem host CEF/Chromium real** (`46f4406`). Consolidação e §12-6 honesto em [`P6-ENGINE.md`](P6-ENGINE.md) |
| 7 | HumanControl / Flare Handoff (produto) | **Mergeado @ `3cc43c1` atrás de flag (P0+P1+integração); camada de produto pendente** | Crate `rowser-stream` mergeada (`659309c`): estados/token/WS/input/`GatedTab`/crop/webhook, E2E com Raptors reais, clippy 0; p95 assertado ≤250 ms (medido 54–71 ms); desconexão→`human_disconnected`/resume; `human_control` em `browse-relay/src/human_control.rs` atrás da flag; sem deploy, 35 tools default intactas; limitações em §14.1 |

> **Integração atual (2026-12-15):** branch `rowser-integration` @ `803902f` (código da Fase 3 +
> p4-relay; docs consolidados na branch; commits locais, sem push). E2E reais verdes
> (`rowse_e2e`, `rowse_act_e2e`, `ax_e2e`, `ax_roundtrip`, `som`, `stream_b10`,
> `protocol_send_gate`, `human_control`, `token_budget`, `imprint_*`); flag Rowser OFF preserva
> 35 tools MCP/36 registradas e protocolo v3. Detalhes e limites em [`PERCEPTION.md`](PERCEPTION.md),
> [`INTEGRATION.md`](INTEGRATION.md) e [`FLARE-AUDIT-TUNNEL.md`](FLARE-AUDIT-TUNNEL.md) §8.
> Retratos históricos abaixo (§1, notas datadas) são preservados sem reescrita.

> **Atualização datada 2026-12-15 (estado final da Fase 1 @ `3cc43c1`):** **P0-R3 e
> P0-R4 (core) feitos**; **P1-06/07/08/09/10/11/12/13 feitos** atrás de flag (com as
> ressalvas honestas da tabela); **P3-07 (`act`) feito**; **P2-04/P2-06 feitos**;
> **P5-02/04/05 feitos** (+ `vault_totp`); **`rowser-stream` mergeado @ `3cc43c1`** com
> `human_control` atrás de flag; RA-STREAM-01/02/03/04/06 aplicados (`f4312f1`) e
> baseline P6-01 (`e87932d`). **Seguem abertos (não declarar fechado):** P0-R1
> (PR/main) e P0-R2 (org) — gates do operador; soak de 1 h; egresso público/WebRTC/DNS;
> IndexedDB real; corpus formal P6-01; restante RA-STYLE/RA-PERF/RA-ENG. O backlog
> §3–§9 e o §1 são preservados como histórico; o estado corrente é esta nota + a tabela.
>
> **Atualização gap-wave 2026-12-15 (@ `4269f50`, supersede os itens citados acima):**
> soak **300 s medido** (39.538 hunts/316.304 tasks, RSS 5544→5732 kB +188 kB slope
> 0,63 kB/s, fds 10→10, threads 6→6, zumbis 0, permits 0; baseline 30 s; 1 h
> `SOAK_FULL=1` manual ainda **não rodado**); **100 browser-context create/dispose**
> `browser_context_lifecycle` (`ace2d10`, browser-level direto no Raptor; relay/extensão
> segue sem `createBrowserContext` — [`CDP-LIMITS.md`](CDP-LIMITS.md); processo-por-Raptor
> permanece); **kill+supervisor em teste único** `hunt_kill_supervisor` (`dd41727`+merge
> `43f62ba`); **egress/bypass/WebRTC via tool** medidos ([`EGRESS-MEASUREMENTS.md`](EGRESS-MEASUREMENTS.md),
> `4287ddc`) com **407 autenticado via tool NÃO suportado** (superado pela nota final2 abaixo); RA-STREAM-05 **parcial** e
> RA-STREAM-07 **aplicado** (`1f7f178`). Seguem abertos: 1 h soak manual; 407 via tool
> (Fetch/`proxyRef` — decisão/aceite do operador ou P1-03/P5-08); egress público/DNS leak
> formal; P0-R1/P0-R2/P6-03 (gates do operador). **Não declarar a fase fechada** se
> 407 via tool/1 h forem exigidos como escritos no §12 (ver §12).
>
> **Pesquisas 5–6 consolidadas 2026-12-15 (`research2-docs` @ `6610597`):**
> [`RUST-PERF-LOWLEVEL.md`](RUST-PERF-LOWLEVEL.md) e [`RUST-LLM-AGENTS.md`](RUST-LLM-AGENTS.md)
> (síntese em [`RESEARCH-SYNTHESIS.md`](RESEARCH-SYNTHESIS.md) §1A; backlog `PF-*` §6 e
> `LA-*` §7 em [`RESEARCH-ACTIONS.md`](RESEARCH-ACTIONS.md)). **Nada de PF-*/LA-* aplicado**
> e nenhum gate da Fase 1 (§12/test7) alterado: PF-P0/PF-P1 (baseline/dhat/cópias/opt-level/
> alocador medidos) e LA-P0/LA-P1 (`outputSchema`, erro tool≠protocol, modelo-alvo tokenizer,
> conformance S7, spikes `rmcp`/`rust-mcp-sdk`) seguem pendentes na fila de medição.
>
> **Atualização final2 @ `eee9661` (2026-12-15; supersede o 407/soak/LA-P0 acima):**
> integração com `p1-proxy-auth` (`cab3b7c`/`a373bc7`) e `la-p0` (`c00ac0f`/`eee9661`),
> além de research2 (`d431b99`). **407 autenticado via tool FECHADO** (HTTP+CONNECT,
> [`EGRESS-MEASUREMENTS.md`](EGRESS-MEASUREMENTS.md); limites cert TLS/capability-mint/SOCKS).
> **LA-P0 aplicado** (`outputSchema` dos 3 tools + conformance `tools/list` real);
> contagens OFF 35/36 e ON 46/47 agora **MEDIDAS** via `tools/list` MCP stdio `--tools all`
> (Labs `pdf` off/on) — não só derivadas; superfície `plain` do OpenCode tem menos (anotar
> onde citado). **Pendentes:** soak 1 h (em background `p1-soak-ext-3600s.log`; 300 s já
> medido estável), egress público/DNS leak formal + aceite do operador das evidências
> locais, gates do operador P0-R1/P0-R2/P6-03; LA-P0-03/LA-P1/PF-* (research, §12/§3).
>
> **Fechamento Fase 1 @ `9bef366` (2026-12-15; supersede soak/test8/§12 acima):**
> **soak 1 h FECHADO/medido** (`p1-soak-ext-3600s.log`: requested=3600s
> elapsed=3600,16957s hunts=485524 tasks=3884192 factory_calls_delta=3884192
> rss_kb 5500->5108 delta -392 slope -0,1 kB/s allowed +8192 fds 10->10
> threads 6->6 zombie_children 0->0; test result 7 passed 0 failed finished
> 3601,68s; EXIT:0); gate workspace final **EXIT 0, 1094 passed/0 failed/2 ignored**
> (`int-workspace-test8.log`/`phase1-final-tests.log`); fmt/clippy 0; LA-P0 aplicado
> (`c00ac0f`/`eee9661`). **Critérios §12 da Fase 1 medidos atendidos tecnicamente**
> (detalhe/ressalvas no §12): 2 Raptors isolados por processo, egress/bypass/WebRTC via
> tool + 407 HTTP+CONNECT, 100 browser-contexts browser-level, kill+supervisor em teste
> único, Hunt8 fake ~0,9–1,2 ms (<50 ms), `spawn_raptor`/`hunt` registradas, zero segredo
> em log (telemetria/P0-R3/LA-P0). **Ressalvas p/ aceite formal do operador:** egress
> público/STUN público/DNS leak formal não medidos (evidência local via tool); HTTPS
> CONNECT autenticado com túnel provado mas página TLS não carrega sem flag insegura
> (cert self-signed); capability-mint falha fechado no `proxyRef`; SOCKS5/Digest/NTLM auth
> não medidos; 100 contexts browser-level ≠ processo-por-Raptor (relay/extensão sem
> `createBrowserContext`, [`CDP-LIMITS.md`](CDP-LIMITS.md)). Fase 0 segue **não declarada
> fechada** por P0-R1/R2 (gates do operador); P6-03 parked — **não iniciar Fase 6**.
> Próxima: Fase 2 (`PHASE-2-HANDOFF.md`), backlog §5/§10.

> **Atualização Fase 3 @ `803902f` (2026-12-15; supersede só o retrato da Fase 3):**
> linhas P3-08..P3-11 integradas e medidas: corpus real 12 páginas mediana **92,30%** o200k
> (alvo provisório GPT-4o; `chars/4` erra **42,88%** no AX → **LA-P1-03 disparado**; `token_budget`
> revalidado pós-merge), round-trip **58/58 = 100%** (16 roles; fixture loopback), poda por
> proptest determinístico (2 testes/300 árvores), p95 5k **375 ms O2 / 613 ms debug**, caps
> `MAX_AX_NODES=20_000`/`MAX_AX_BYTES=2_000_000` com `ResourceExhausted`, `mode:"aria"`
> byte-idêntico e OOPIF como limitação medida; SoM `screenshot{som:true}` com B10 primeiro
> (6 testes `som`, 5 em Chrome + 72 lib). Contrato e números completos em [`PERCEPTION.md`](PERCEPTION.md);
> detalhes em [`PERCEPTION-TOKENS.md`](PERCEPTION-TOKENS.md) e [`SOM.md`](SOM.md).
> Na paralela: p4-relay (`8304a9c`) fechou B10 no stream, unificação `request_flare`↔`HumanControl`,
> gate `protocol_send` no dispatch e reaper durável; p5-vault (`2f05c8d`) entregou registry/audit
> em crate-level com wiring pendente; research-pf mediu PF-P0-01 e confirmou P6-01 1 host/200
> pendente. **Nenhuma fase 0/4/5/6 é declarada fechada** por esta nota.

> **Atualização Fase 4/5 @ `bfc1628` (2026-12-15; supersede só o que cita):** p4-core (`00ddb3e`)
> fechou o gate de pausa no driver/`check_lease` (`execute` aninhado via seam, `nested_execute_gate`),
> renovou a capability expirada em `Paused` (`view:"renewed"`/`token_renewed`, supersede) e
> reconciliou as trilhas de audit; p4-acceptance (`b19010c`) entregou os 4 testes formais do §12-4;
> p5-wiring (`0c1df3b`) plugou o `ScopedSecretRegistry` e o `VaultAuditRecord` no caminho vivo
> (residuais G1/G2 em [`VAULT-AUDIT.md`](VAULT-AUDIT.md)); research-product-desktop (`ef6f160`)
> adicionou o conceito desktop/web §8 + wireframe ([`PRODUCT-VISUAL.md`](PRODUCT-VISUAL.md)).
> **Fase 4: critérios §12-4 medidos tecnicamente com ressalvas, aceite formal = operador;
> Fases 0/5/6 continuam não fechadas e P6-03 intocado.** Status de pesquisa inalterados: LA-P0-03
> medido (alvo provisório), PF-P0-02 bloqueado (dhat), P6-01 baseline 1 host (corpus ≥200 pendente).
>
> **Atualização Fase 6 @ `b6398f3` (2026-12-15; supersede só o estado da Fase 6/P6-01 acima):**
> diretiva do operador de ~21:25 UTC registrada (**P6-03 go registrado** para executar a
> Fase 6 — não é aceite formal nem prova de que os 3 gatilhos do `ARCHITECTURE.md` §4
> estejam satisfeitos). Wave 1 integrada: **P6-01** corpus de **216 sessões** com
> **40,1% bloqueado**, mas atribuição a tells **não provada** (egresso único; mesmos
> tells em 100% das sessões) e capacidade travada pelo cgroup de pids (~6; teto seguro
> medido 4; por memória 22–81) — [`P6-01-CORPUS.md`](P6-01-CORPUS.md); **P6-02** CEF
> prebuilt pinado **medido e recomendado** (não «preterido»: a letra do §12-6 não se
> cumpre; sem runtime CEF, sem build CMake no host, sem checkout Chromium) —
> [`ENGINE-EVAL.md`](ENGINE-EVAL.md); **P6-04** scaffold `engine/**` + bridge `cxx`
> hello-world **5/5** standalone, **sem** checkout/build Chromium (inviável no host:
> sem depot_tools/gn/clang, load 25–31), Path B CEF recomendado; **P6-05** `trait
> Engine` + `CdpEngine` + seam `ContentEngine` fail-closed, **17 testes** e rollback
> no nível do trait. A lane `p6-05b-content-engine` (ContentEngine real + paridade +
> rollback com backend real) estava **pendente** nesta consolidação. **§12-6 não
> fechado** — tabela honesta item a item em [`P6-ENGINE.md`](P6-ENGINE.md) §7 e no
> §12 abaixo. Retratos históricos anteriores são preservados sem reescrita.
>
> **Follow-up Fase 6 `p6-05b` @ `2716885` (2026-12-15; supersede só o "pendente"
> acima):** `ContentEngine` dirige agora um **host process separado** por
> protocolo JSONL fechado v1 (`HostBackend`/`HostConfig`, `HostOp`
> Hello/OpenTab/AttachTab/Tabs/CloseTab/Navigate/Act/Read/AxSnapshot/Shutdown;
> `EngineConfig.content_host`, `rollback()` zera o host) — crate **26 testes**
> (lib 6, `conformance_cdp` 4 Chrome real, `conformance_memory` 2,
> `content_host` 9, `selection` 5; commit `46f4406`). **Paridade provada =
> contrato de fronteira contra host double em memória** (checks idênticos
> ×`CdpEngine`; `capture() = None`; AX/act/navegação do double) e **rollback
> provado** com tripwire de processo + Chrome real — **não** é browser/CEF/
> Chromium real, sem runtime CEF, sem paridade de renderização/JS. Bridge
> `cxx` hello-world re-medida **5/5 standalone, não ligada** ao workspace
> (sem `cxx` no `Cargo.lock`). **§12-6 continua não fechado**: gatilhos 1/2/3
> sem evidência completa, CEF recomendado ≠ preterido, bridge sem Chromium/
> host real. Desfecho provável = `PHASE-6-CONTINUE.md` (orquestrador);
> [`P6-ENGINE.md`](P6-ENGINE.md) §6–§7.

## Status das tarefas (medido @ `3cc43c1`, 2026-12-15)

| ID | Status | SHA | Evidência / limite honesto |
|---|---|---|---|
| P0-R3 | **Fechado** | `8c63bdb` | `browse-script` recusa `eval`/`page.evaluate`/`locator.evaluate`/`query` (`$$eval`/`evaluateAll`) em aba com registry de segredo (mesmo erro do `eval`, sem valor, antes do attach); teste `browse-script --test execute_secret_guard` |
| P1-06 | Feito (crate) | `571385d` | `rowser-raptor`: ator/estados/cancel token pai→filho/sem `Mutex`; 5 unit + 16 integração. Sem adaptador de driver real (fica P1-07/P1-08) |
| P1-07 | Feito (crate) | `1cce7ff` | `rowser-pack`: `PackLimits`, scheduler, Hunt validate/barrier/`CollectAll`/`FailFast`/timeout/drain; 15 unit + 12 integração; p95 barrier 8 ~0,9–1,2 ms <50 ms (fake, sem Chrome) |
| P1-08 | Feito atrás de flag | `38f9559` | `launch_raptor` erro tipado `isolated_context_not_available`, sem fallback p/ perfil do usuário, cleanup/perfil `0700`, endpoint loopback; `spawn_raptor`/`destroy_raptor` com 2 Raptors reais; flag OFF 6 / ON 13+1 (relay) |
| P1-09 | Feito atrás de flag | `26b1b09` (merge `606c540`); `supervise` `dd41727` | Tool `hunt` registrada: tasks 1..8, validação completa antes de spawnar, sem `eval`/JS/`steps`; `collectAll`/`failFast`/`barrier`/timeout com cleanup dos Raptors da chamada; arg opcional `supervise` (default `true`, só `CollectAll`, repõe ≤1× `driver_lost`) (ver `INTEGRATION.md`) |
| P1-10 | Feito atrás de flag | `38f9559` | Flank `geolocation` por Raptor + TZ/locale/UA/viewport/geo testados (`raptor_flank`, `spawn_raptor`, `rowse_e2e`); `grantPermissions` é browser-level no processo dedicado; OOPIF/worker fora |
| P1-11 | Feito (decisão medida) | `a145376` | [`CDP-LIMITS.md`](CDP-LIMITS.md): relay/extensão Chrome 159 recusa `Target.createBrowserContext`/browser-level `Not allowed`, TZ/locale só trusted clients; mantém processo-por-Raptor |
| P1-12 | Feito (soak 1 h medido) | `84c6133` + gap-wave `@4269f50` + soak-ext 3600s | Soak curto 3 s + **300 s medido** (39.538 hunts/316.304 tasks, RSS 5544→5732 kB +188 kB slope 0,63 kB/s, fds 10→10, threads 6→6, zumbis 0, permits 0; baseline 30 s) + **1 h medido** (requested=3600s elapsed=3600,16957s hunts=485524 tasks=3884192 factory_calls_delta=3884192 RSS 5500→5108 kB delta -392 slope -0,1 kB/s allowed +8192 fds 10→10 threads 6→6 zombie_children 0→0; 7 passed finished 3601,68s EXIT:0, `p1-soak-ext-3600s.log`); failpoints/supervisor `driver_lost`→Failed→novo Raptor (`CollectAll`), `FailFast` sem reposição; 100 targets create/dispose `getTargets` 3→3, fds 13→13 (válido); kill Chrome real → falha sem zumbi + relaunch. Kill+supervisor em **teste único** (`hunt_kill_supervisor`, `dd41727`); 100 browser-contexts browser-level medidos (`browser_context_lifecycle`, `ace2d10`) |
| P1-13 | Feito (crate) | `1cce7ff` | Telemetria metadata-only: ids Swarm/outcome/duração, sem texto livre/segredo (canário ausente provado) |
| P3-01 | Feito (escopo real diverge do plano) | protótipo `ea7337c`; integração `rowse.rs` | `Accessibility.getFullAXTree` via `TabDriver::protocol_send` (`collect_ax` `rowse.rs:836`), não em `browse-cdp/src/ax.rs` como o plano previa. Frames/OOPIF: sessão principal só; limitação medida (§12-3). |
| P3-02 | Feito (escopo real diverge do plano) | `a269f65` | `prune_ax_nodes` `rowse.rs:780` (não `browse-page/src/ax/prune.rs`): focused/acionável/role/name invariantes, `ignored` descartado, nome 100 chars; proptest determinístico 300 árvores (`ax_props`). |
| P3-03 | Feito | `a269f65` | Bounds por `backendNodeId` (`DOM.getBoxModel`, fallback `getContentQuads`) em janela de 16 concorrentes (`AX_BOUNDS_CONCURRENCY` `rowse.rs:641`); sem cache entre snapshots; interseção com viewport não é aplicada no AX (bounds do box). |
| P3-04 | Feito parcial | `a269f65` | Refs `eN` cunhadas por snapshot e cacheadas por aba/documento; serializer `compact` + JSON `ax`; **`diff` não implementado** (fora do schema). |
| P3-05 | Feito atrás de flag | `a269f65` | `ax_snapshot` com `mode` `compact`/`aria`/`ax`; `maxItems`/`maxTokens` truncam com `truncated`; `mode:"aria"` byte-idêntico ao `snapshot`; `output_schema` só em `mode:"ax"` (LA-P0-01). |
| P3-06 | Feito por desenho (sem `redact.rs`) | `a269f65` | `value` nunca é lido nem emitido; descendentes `StaticText`/`InlineTextBox` sob roles de valor são podados (`ax_value_text_nodes` `rowse.rs:738`); canários cobertos em E2E. Não há redaction textual de `value` porque ele não entra. |
| P3-07 | Feito atrás de flag | `0704832` (+`48805e8`) | Tool `act` por `ref`/`backendNodeId` com recheck `DOM.describeNode`; sem CSS de nome/id, sem `secret_ref`/JS, texto não ecoado; lease gate inclui `act`/`vault_fill`/`vault_totp`; `rowse_tools` 18, `rowse_act_e2e` 1. Limites: frame principal, refs `aria` fora, sem hit-test/upload/drag/dialog |
| P3-08 | Feito atrás de flag | `30a189a` (doc `dfd7974`, merge `4e386fb`) | `screenshot{som:true}` opção (não tool nova; capture 11): só viewport PNG, cap 80, mapa `n→backend/role/name/bounds`; B10 antes de captura/AX; 6 testes `som` (5 Chrome) + 72 lib + 91 regressão; sem p95 de latência. [`SOM.md`](SOM.md) |
| P3-09 | Medido (LA-P0-03 medido; LA-P1-03 disparado) | `2a20502` (merge `03bb737`) | Corpus 12 páginas reais offline (2.047.641 bytes, sha256 no manifest; CSP `default-src 'none'`): mediana **92,30%** o200k (chars4 95,17%, cl100k 92,25%, hf_gpt2 94,71%); 4/12 <80%; alvo provisório GPT-4o (DeepSeek 1214 sem tokenizer público); erro chars/4 AX mediana 42,88% → LA-P1-03. [`PERCEPTION-TOKENS.md`](PERCEPTION-TOKENS.md) |
| P3-10 | Medido | `67d0eb5` (merge `ff3734a`) | `ax_roundtrip` **58/58 = 100%** (16 roles; 9 `<option>` sem box excluídos e contados; probe1 91,23% corrigido no teste); fixture loopback sem re-render/SPA. [`PERCEPTION.md`](PERCEPTION.md) §3.2 |
| P3-11 | Medido | `a269f65` + bench `e49b9fb` | p95 5k **375 ms O2** (613 ms debug; budget 500/1000); caps `MAX_AX_NODES=20_000`/`MAX_AX_BYTES=2_000_000` com `ResourceExhausted` antes de serializar; `mode:"aria"` byte-idêntico; OOPIF limitação medida; bench poda release p50 2,87/p95 9,37 ms. [`PERCEPTION.md`](PERCEPTION.md) §3.4–3.7 |
| P4-04/05/07 + gate | Fechados no relay/driver; §12-4 medido com ressalvas (fase não fechada) | `8304a9c` + `00ddb3e` + `b19010c` | B10 no stream (`stream_b10`), `request_flare`↔`HumanControl` (`flare_unified`), gate no dispatch (`protocol_send_gate`) e no driver/`check_lease` (`nested_execute_gate`), reaper durável (`durable_reaper` 2), renovação de token em `Paused` expirado, reconciliação; `flare_acceptance` **4/0** (§12-4). Limites: `execute` real não linkado, `foreground`, WebRTC não iniciado. [`FLARE-AUDIT-TUNNEL.md`](FLARE-AUDIT-TUNNEL.md) §8/§8.8 |
| P5-09/P5-10 | Wiring vivo + residuais G1/G2 **fechados com limites** | `2f05c8d` + `0c1df3b` + `eb72999` | `ScopedSecretRegistry` por aba zeroize/quotas/B10/formas e clear paths; `VaultAuditRecord` no dispatch com ids/`tab_hash`/`jti_hash`/proveniência sem valor, `reason` estrutural e `execute` interno auditado; `vault_wiring`/`vault_residual` 33, `rowse_e2e` 1 Chrome, `rowser-vault` 63, `browse-page` 116. Limites em [`VAULT-AUDIT.md`](VAULT-AUDIT.md) §6 |
| P5-07 | Entregue crate-level; mailbox real parked (`handoff`) | `4bccc44` | `rowser-vault/src/otp/`: webhook HTTP + IMAP (transporte injetável), erros fechados, `OtpCode` zeroizing, cache single-use, `resolve_before_flare`; `rowser-vault` 89/0; wiring no `request_flare` = API/doc; mailbox real = gate humano. [`OTP.md`](OTP.md) |
| P5-02 (OpenBao ponta-a-ponta) | Resolver opt-in + backoff provado em fake | `1330317` (merge `8100619`) | `OpenBaoSecretResolver` em `vault_resolver.rs`, labels fechados, origins bound, zero fallback env/plaintext; `vault_unavailable` 5/0, `audit_ids` 4/0; **não instalado por default**; sem OpenBao/TLS real. [`VAULT-AUDIT.md`](VAULT-AUDIT.md) §4 |
| PF-P0-01 | Baseline medido (nada aplicado) | `4556f9c` | 5 hotspots p50/p95/p99/p999 em release, N e fixture; `ax_prune` 5k p50 3,037/p95 5,968 ms; `jpeg_crop_encode` 1280×720 p50 12,28 ms. [`PF-P0-BASELINE.md`](PF-P0-BASELINE.md) |
| PF-P0-02 | **Bloqueado** | `4556f9c` | `dhat` fora do cache offline (sem valgrind/heaptrack/perf); proxy de bytes retidos rotulado + contagem analítica [C] — **nunca chamado de dhat**. Próximo: dhat como dev-dep quando a lane dona permitir Cargo.toml + rede |
| P6-01 | Baseline re-medido (1 host) | `4556f9c` | `headless_tells` 1 passed 0,92 s @ `07b2f3c`; corpus ≥200 sessões **não medido**; P6-02 não iniciado; P6-03 intocado |
| P0-R4 | Feito (core) | `8d88f86` (merge `0e3ce14`) | Edition 2024, toolchain pinada 1.99.1, rustfmt 160/Max, lints core deny/warn. **Pendente:** MSRV/`rust-version`, `pedantic`/`missing_docs`/`unreachable_pub`/`allow_attributes` por onda, `#[non_exhaustive]`, `# Errors` (RA-STYLE-01..08) |
| P2-04 | Feito (decisão explícita) | `c7cd575` (merge `467b61a`) | Spike IDB medido → `PartialCapture` explícito (`partial:true`); IndexedDB real **não** capturado |
| P2-06 | Feito atrás de flag | `c7cd575` (merge `467b61a`) | Store atômico 0600 só-cifrado quando há env key estável (`persisted:true`); sem env key, memória (`persisted:false`) |
| P5-02/04/05 | Feitos (crate) | `2b6cc8f` (merge `9584d49`) | `rowser-vault`: cliente OpenBao KV2, capability+lease+replay, fill cego no Raptor. `vault_fill`/`vault_totp` atrás da flag |
| RA-STREAM-01/02/03/04/06 | Aplicados | `f4312f1` (merge `6ffbb2e`) | WS bounded 64/128 MiB, screencast latest-only fila 2 + ack single task, base64 `spawn_blocking` >128 KiB, broadcast 512/256, `StreamStats`. **Limites:** soak RSS 2 min sem consumidor do aceite RA-STREAM-02 **não reexecutado** (300 s do soak P1-12 medido é outro harness) |
| RA-STREAM-05 | **Parcial** | `1f7f178` (merge `d591169`) | `browse-cdp` network bounded 512 + reserva terminal 64 e console bounded 256 (reserva 1) + drop counters em `StreamStats`; `browse-bidi/src/capture.rs` ainda `unbounded_channel`, fora do escopo desta lane |
| RA-STREAM-07 | **Aplicado** | `1f7f178` (merge `d591169`) | `StreamMetrics` (`frames_sent`/`dropped_frames`/`coalesced_frames`/`status_dropped`) no `rowser-stream` + status JSON aditivo + semântica do ack documentada (ADR-12: auditoria/latência + janela soft, não crédito de flow-control) |
| P1-02 (100 contexts) | Feito (browser-level no Raptor) | `ace2d10` (merge `ed61bfb`) | `browse-cdp/tests/browser_context_lifecycle.rs`: 100 `createBrowserContext`/`disposeBrowserContext` 512 ms, `getBrowserContexts` 0→0, `getTargets` 3→3, fds 13→13, `disposeOnDetach` ciclo 0; 2 contexts isolam cookies/localStorage. Via `RaptorDriver::send_browser_command` (raw browser-level novo); relay/extensão segue sem `createBrowserContext` ([`CDP-LIMITS.md`](CDP-LIMITS.md)); processo-por-Raptor permanece; teste antigo 100 targets (`context_lifecycle`) segue válido |
| P1-12 (kill+supervisor) | Feito (teste único) | `dd41727` (merge `43f62ba`) | `hunt_kill_supervisor`: mata PID Chrome mid-Hunt → probe `driver_lost` (frames bounded/closed) → `Failed/driver_lost` → supervisor do `HuntTool` em `CollectAll` repõe ≤1× com deadline restante/novo `raptor_id`; irmã segue; cleanup 0 processos/perfis. `supervise` arg opcional default `true` só `CollectAll`; `FailFast` nunca repõe; URL recusada não retenta. Limites: irmã sequencial no teste, reposição pós-drain, kill no launch classifica `failed` sem retry |
| P1-03/P1-04 (egress) | Medido via tool (**407 autenticado FECHADO** HTTP+CONNECT, `a373bc7`) | `4287ddc` (merge `4269f50`); proxy-auth `a373bc7` (merge `cab3b7c`) | [`EGRESS-MEASUREMENTS.md`](EGRESS-MEASUREMENTS.md): egress via tool proxy A/B 127.0.0.1/127.0.0.2 distintos; bypass IPv4 real honrado; DNS via proxy; HTTP 407 autenticado via `flank.proxyRef`+`Fetch` → `proxied-ok`; HTTPS CONNECT 407 autenticado → túnel TLS bytes>0 (página TLS não carrega: cert self-signed, sem flag insegura); negativos zero-launch/canário ausente; userinfo `ERR_NO_SUPPORTED_PROXIES`, output `configured` sem segredo; WebRTC host mDNS, srflx STUN local 127.0.0.1 com egress 127.0.0.2 (não segue proxy HTTP); egress público/DNS intercept/STUN público **não medidos** |
| LA-P0-01/02/04/05 | Aplicado/auditado/medido (`c00ac0f`, merge `eee9661`) | `c00ac0f` | `outputSchema` em `ax_snapshot`/`vault_fill`/`human_control`; erro tool≠protocol já `isError:true` (teste MCP); `tools/list` real stdio `--tools all`: OFF 35/36, ON 46/47 (Labs off/on) — superfície `plain` tem menos, não medida. **LA-P0-03 medido na Fase 3** (`2a20502`): alvo provisório `o200k`, erro do `chars/4` 42,88% no AX → LA-P1-03 disparado; `maxTokens*4` continua até decisão do alvo ([`PERCEPTION-TOKENS.md`](PERCEPTION-TOKENS.md)) |
| P6-01 (RA-ENG-07) | Baseline aplicado | `e87932d` (merge `4026300`) | [`P6-01-HEADLESS-TELLS.md`](P6-01-HEADLESS-TELLS.md): 1 host Chrome 159 (webdriver/UA/screen/WebGL etc.); corpus formal ≥200 sessões **pendente**; mitigação não aplicada |
| stream/`human_control` | Mergeado atrás de flag | `659309c` (merge final `3cc43c1`) | Crate `rowser-stream` + tool relay atrás da flag; token out-of-band; limitações honestas no §14.1 e em `HUMAN-CONTROL.md` |
| P0-R1 / P0-R2 / P6-03 | **Gates do operador** | — | PR/merge p/ `main`, decisão de org/visibilidade e go/no-go da fase 6 **não são** tarefas de lane; fase 6 não inicia sem P6-03 |

## 1. Estado medido (2026-12-15)

| Fase | Entrega | Status | Evidência |
|---|---|---|---|
| **0** | `rowser` CLI/pacote, alias `ephemeral-browse`, marca, updater isolado, docs + contrato das 9 tools | **FEITA em branch local** | `rowser-phase0` @ `112774a`,`398f974`; 829 testes / 0 falhas; clippy 0; relay vivo mesmo pid/porta; falta PR/merge e gate G0 (org) |
| **1** | Raptor isolado (`Target.createBrowserContext`) + Flank (proxy/TZ/locale/viewport) | **PROTÓTIPO** | `rowser-phase1` @ `680b95d`, `browse-cdp/tests/browser_context.rs` (2 testes verdes, 4 runs); produto inexistente. Atualização 2026-12-15: Flank hardening (`flank_hardening.rs`, 5 testes Chrome real) provou HTTPS `CONNECT`+407 com túnel TLS, bypass, SOCKS5 e egress isolado no Chrome; relay `chrome.debugger` segue não provado e o driver integrado não faz auth de proxy |
| **2** | Imprint (cookies/localStorage/IndexedDB cifrado, clone) | desenho | `ARCHITECTURE.md` §5, `TOOLS.md` §8–9, research §3.4/§4-F2 |
| **3** | Perception (`ax_snapshot` AXTree + bounds + SoM + tokens) | desenho | `ARCHITECTURE.md` §4–5, `TOOLS.md` §4, research §3.3 |
| **4** | Flare (pausa por Raptor, túnel single-use TTL) | desenho | `ARCHITECTURE.md` §5, `TOOLS.md` §7, `SECURITY.md` §3 |
| **5** | Vault (`rowser-vault`, TOTP/OTP, zeroize) | desenho | `ARCHITECTURE.md` §5, `TOOLS.md` §6, research §4-F5 |
| **6** | Engine `//content` + `cxx::bridge` | **gatilho, não iniciar** | `ARCHITECTURE.md` §4 (3 gatilhos objetivos) |

## 2. Convenções do backlog

- **E (esforço):** `S` ≤ ½ sessão de subagente · `M` = 1 sessão · `L` = 2–3 sessões ou exige spike.
- **Deps:** IDs que precisam estar mergeados antes de começar.
- **Teste (atalhos):**
  - `F` = `cargo fmt --all -- --check`
  - `G1` = `cargo clippy --workspace --all-targets --locked -- -D warnings`
  - `G2` = `BROWSE_TEST_CHROME=/tmp/opencode/chrome/chrome-linux64/chrome CARGO_TARGET_DIR=/tmp/opencode/target-<lane> cargo test --workspace --locked -- --test-threads=1`
  - `T1 <crate> <test>` = `cargo test -p <crate> --test <test> -- --test-threads=1` com as duas env acima
- **Regra de isolamento:** todo trabalho roda em worktree `/tmp/opencode/rowser-*` com
  `CARGO_TARGET_DIR` próprio. Nada toca relay `:19988`, `/root/.local/bin/*`, `opencode.json`,
  OpenBao, painel ou Chrome do operador.

## 3. Fase 0 — resíduos (fechar antes de promover a fase 1)

| ID | Tarefa | Escopo | Deps | Aceite verificável | Teste | E | Risco/gatilho |
|---|---|---|---|---|---|---|---|
| P0-R1 | PR/merge da fase 0 | branch `rowser-phase0` → PR no repo `rowser` | — | diff revisado, 2 commits, `G1`+`G2` verdes, sem push sem autorização | `G1`,`G2` | S | conflito com `browse-*` upstream; resolver só com merge de upstream v0.4.0 |
| P0-R2 | Gate G0 de org/repo | `README.md`, `docs/rowser/*`; confirmar handle/visibilidade `ephemeral.co` | — | decisão registrada no handoff (público/privado, licença Apache-2.0/MIT) | revisão doc | S | exige decisão do operador |
| P0-R3 | Fechar gap P0 `execute`/`page.evaluate` vs registry de segredo | `browse-script/src/*`, `browse-relay/src/tools.rs` | — | `execute` recusa evaluate quando registry da aba não vazio; teste dedicado | `T1 browse-script execute_secret_guard` | M | fura a recusa do `eval`; **bloqueia** aliases de tool (P1-08/P1-09) |
| P0-R4 | Edition 2024 + lints de workspace | `rust/Cargo.toml`, `rust-toolchain.toml`, `rustfmt.toml` | — | `cargo fix --edition` aplicado, `G1`+`G2` verdes, lints do research §1.7 | `F`,`G1`,`G2` | M | diff grande; branch próprio, antes de P1-06 |

## 4. Fase 1 — Raptor + Flank

| ID | Tarefa | Escopo (arquivos prováveis) | Deps | Aceite verificável | Teste | E | Risco/gatilho |
|---|---|---|---|---|---|---|---|
| P1-01 | Driver CDP browser-level | `browse-cdp/src/browser.rs` (novo), `wire.rs`, `lib.rs`, `tests/browser_driver.rs` | — | conecta WS browser-level, cria 2 targets, eventos roteados por `sessionId`, erros tipados (`CdpError`) | `T1 browse-cdp browser_driver` | L | CDP instável → pinar `browser_protocol.json` e Chrome 159 |
| P1-02 | Lifecycle/dispose de contexto | `browse-cdp/src/browser_context.rs` (novo) | P1-01 | `create/dispose` ×100; `Target.getTargets` volta ao baseline; `DropGuard` fecha contexto e target | `T1 browse-cdp context_lifecycle` | M | contexto órfão em crash → reaper + failpoint |
| P1-03 | Proxy + auth por contexto | `browse-cdp/src/proxy_auth.rs` (novo), `tests/proxy_auth.rs` | P1-01 | `Fetch` armado **antes** do navigate; HTTPS `CONNECT` 407→200 contra fixture TLS local; `proxyBypassList` honrado; credencial só via resolver | `T1 browse-cdp proxy_auth` | L | Chrome ignora `proxyServer` em alguns builds → fallback P1-05 |
| P1-04 | Prova de egresso e vazamento | `tests/egress.rs` + echo server fixture | P1-03 | 2 contextos → IPs de egresso distintos (JSON medido); flags WebRTC documentadas; DNS/preconnect observados | `T1 browse-cdp egress` | M | proxy não cobre WebRTC/DNS → gatilho da trilha 1a |
| P1-05 | Launch + pool processo-por-identidade | `browse-cdp/src/launch.rs`, `browse-relay/src/pool.rs` | — | headless pinado com `--user-data-dir`/`--proxy-server`; lê `DevToolsActivePort`; CDP só loopback/UDS + auth local; `kill`+`wait` sem zumbi | `T1 browse-relay pool` | M | porta exposta = falha de segurança; gate obrigatório |
| P1-06 | Ator Raptor (comandos + cancelamento) | crate `rowser-raptor`: `src/actor.rs`, `command.rs`, `state.rs` | P1-02,P1-03 | `mpsc`+`oneshot` por Raptor; `CancellationToken` child do Hunt; estado `Ready/Busy/PausedForHuman/Failed/Closed`; sem `Arc<Mutex>` em `.await` | `T1 rowser-raptor actor` | L | deadlock/backpressure → canais limitados |
| P1-07 | Pack scheduler + Hunt | crate `rowser-pack`: `scheduler.rs`, `hunt.rs`, `limits.rs` | P1-06 | semáforos separados (processos/contextos/CDP em voo); `JoinSet`+`Barrier`; `FailFast`/`CollectAll`; shutdown drena | `T1 rowser-pack hunt` | L | overhead p95 > 50 ms → medir antes de produto |
| P1-08 | Tool `spawn_raptor` | `browse-relay/src/tools.rs`, `browse-page/src/schemas.rs`, `surface.rs` | P1-06,P0-R3 | retorna `raptor_id`+`tab`; isolamento real; sem isolamento → erro `isolated_context_not_available` (nunca aba no perfil do usuário) | `T1 browse-relay spawn_raptor` | M | quebra prompts se substituir `tabs new`; manter dual-name |
| P1-09 | Tool `hunt` | `browse-relay/src/tools.rs`, `browse-pack` | P1-07,P1-08 | valida `tasks`/`concurrency` **antes** de disparar; resultados parciais com `ok:false`; cancelamento cooperativo | `T1 browse-relay hunt` | M | timeout global sem matar Raptors → usar `CancellationToken` |
| P1-10 | Flank de emulação por Raptor | `browse-page/src/emulate.rs`, `browse-cdp/src/browser_context.rs` | P1-01 | TZ/locale/UA/viewport/geo aplicados por sessão; extensão deixa de recusar TZ/locale no caminho novo | `T1 browse-page emulate_raptor` | M | fingerprint incoerente → testar combinações |
| P1-11 | Spike: limite do relay `chrome.debugger` | doc `docs/rowser/CDP-LIMITS.md`; relay de teste em porta/estado próprios | — | resposta medida: `createBrowserContext`/`proxyServer` expostos ou não; decisão registrada | execução manual documentada | S | **não** tocar `:19988`; se exigir, abortar e reportar |
| P1-12 | Soak + failpoints | `tests/soak.rs`, feature `fail` | P1-05,P1-07 | 1 h: RSS slope ≈0, fds/tasks flat, 0 zumbis; kill do browser no meio do Hunt → Raptors `Failed`, supervisor repõe | `cargo test -p browse-pack --test soak --features fail -- --test-threads=1` | M | 8 GB cgroup → ≤4 lanes pesadas |
| P1-13 | Observabilidade mínima | `browse-pack/src/telemetry.rs`, spans `tracing` | P1-06 | span por Raptor/Hunt com `raptor_id`,`browser_context_id`,`target_id`; métricas de fila/contextos; nenhum segredo | `T1 browse-pack telemetry` | S | log com valor de página → scrub obrigatório |

## 5. Fase 2 — Imprint

| ID | Tarefa | Escopo | Deps | Aceite verificável | Teste | E | Risco/gatilho |
|---|---|---|---|---|---|---|---|
| P2-01 | Envelope versionado + schema | crate `rowser-imprint`: `src/envelope.rs` | P1-06 | `ImprintEnvelope{version,id,created_at,origins,entries,bytes,cipher,sha256,aad}`; proptest do parser | `T1 rowser-imprint envelope` | M | schema imutável depois de shipado → versionar |
| P2-02 | Cookies (inclui CHIPS) | `src/cookies.rs` | P2-01 | `Storage.getCookies/setCookies` com `partitionKey`,`sourceScheme`,`expiry`; cookie expirado descartado; golden jar | `T1 rowser-imprint cookies` | M | perda de cookie particionado → fixture dedicada |
| P2-03 | localStorage/sessionStorage | `src/web_storage.rs` | P2-01 | dump/restore por origem em isolated world; cap de bytes; origem fora do escopo recusada | `T1 rowser-imprint web_storage` | M | script em main world = egresso; nunca |
| P2-04 | IndexedDB: spike e limite honesto | `src/idb.rs`, doc `IMPRINT.md` | P2-01 | mede o que CDP cobre; decide dump custom por object store **ou** `PartialCapture` explícito; nunca cópia silenciosamente parcial | `T1 rowser-imprint idb` | L | CDP incompleto → trilha 1a (P2-10) |
| P2-05 | Cifra com AAD | `src/crypto.rs` | P2-01 | XChaCha20-Poly1305 (ou `age` em repouso); AAD = `id/origin/version`; chave errada falha; AAD adulterado falha; `zeroize` no drop | `T1 rowser-imprint crypto` | M | chave em disco → falha de gate |
| P2-06 | Persistência atômica | `src/store.rs` | P2-05 | `temp`+`rename`, modo 0600, só ciphertext+sha256+metadados; varredura por strings conhecidas = 0 | `T1 rowser-imprint store` | S | plaintext temporário → escrever cifrado direto |
| P2-07 | Clone entre Raptors | `src/clone.rs` | P1-06,P2-02,P2-03,P2-05 | cookies antes da navegação, storage após origem; ≥2 Raptors logados e isolados; fonte inalterada | `T1 rowser-imprint clone` | L | clone herda sessão de outra tarefa → só por `imprint_id` explícito |
| P2-08 | Tools `imprint_save`/`imprint_clone` | `browse-relay/src/tools.rs`, `surface.rs` | P2-07 | retorno com `sha256`/`entries`/`bytes`; `MAX_IMPRINT_BYTES` → `ResourceExhausted`; erro nunca dumpa estado | `T1 browse-relay imprint_tools` | M | superfície MCP muda → dual-name e doc |
| P2-09 | Soak de clones | `tests/clone_soak.rs` | P2-08 | 100 clones: RSS flat ±5%, sem fd leak, contextos voltam ao baseline | `T1 rowser-imprint clone_soak` | M | memória do Chromium fora do pool → medir RSS |
| P2-10 | Fallback cópia de perfil (trilha 1a) | `src/profile_copy.rs`, doc | P1-05,P2-04 | copia `user-data-dir` com browser parado; restaura em processo novo; decisão de uso registrada | `T1 rowser-imprint profile_copy` | M | corrupção de perfil → copiar com lock e verificar |

## 6. Fase 3 — Perception (AXTree/SoM)

| ID | Tarefa | Escopo | Deps | Aceite verificável | Teste | E | Risco/gatilho |
|---|---|---|---|---|---|---|---|
| P3-01 | Fetch de AXTree | `browse-cdp/src/ax.rs` (novo) | — | `Accessibility.enable` + `getFullAXTree`; frames/OOPIF cobertos ou limitação documentada; nós crus tipados | `T1 browse-cdp ax_tree` | M | OOPIF sem AX → sessão por frame |
| P3-02 | Normalização e poda | `browse-page/src/ax/prune.rs` | P3-01 | descarta `ignored`/área zero; colapsa container genérico de filho único; mantém foco/role/nome; trunca nome; proptest não remove nó acionável | `T1 browse-page ax_prune` | M | poda agressiva perde alvo → property test |
| P3-03 | Bounds | `browse-page/src/ax/bounds.rs` | P3-01 | `DOM.getBoxModel`/`getContentQuads` por `backendNodeId`, cache + concorrência limitada, interseção com viewport | `T1 browse-page ax_bounds` | M | custo por nó → bulk via `DOMSnapshot` se p95 estourar |
| P3-04 | Serializer compacto + refs `eN` | `browse-page/src/ax/serialize.rs` | P3-02 | `eN`↔`backendNodeId` estável enquanto o nó existir; modo `diff`; uma linha por nó | `T1 browse-page ax_serialize` | M | ref instável quebra prompts → teste de reuso |
| P3-05 | Tool `ax_snapshot` | `browse-page/src/tools.rs`, `schemas.rs` | P3-04 | `mode: compact/aria/ax`; `maxItems` trunca com `truncated:true`; `mode:aria` byte-idêntico ao `snapshot` atual | `T1 browse-page ax_snapshot` | M | regressão do snapshot atual → golden byte-a-byte |
| P3-06 | Redação de valor sensível | `browse-page/src/ax/redact.rs` | P3-05 | campo `password`/segredo nunca em claro; registry da aba scrubado; teste com fixture | `T1 browse-page ax_redact` | S | AX expõe `value` → redigir por role e registry |
| P3-07 | Tool `act` por `backendNodeId` | `browse-page/src/tools.rs`, `actions.rs` | P3-04 | resolve nó e despacha input; nunca CSS derivado de nome/id da página; preserva erros das tools granulares | `T1 browse-page act` | L | nó detached entre snapshot e ação → recheck |
| P3-08 | SoM sob demanda | `browse-capture/src/som.rs` | P3-03 | overlay numerado + mapa `número→backendNodeId`; só quando pedido; nunca percepção primária | `T1 browse-capture som` | M | screenshot com senha revelada → B10 primeiro |
| P3-09 | Medição de tokens | `tests/token_budget.rs` + corpus ≥10 páginas | P3-05 | mediana ≥80% menos tokens que HTML cru; números gravados por página | `T1 browse-page token_budget` | M | tokenizer do modelo alvo incerto → registrar método |
| P3-10 | Round-trip de ação | `tests/ax_roundtrip.rs` | P3-07 | ≥95% dos nós acionáveis agem no elemento correto | `T1 browse-page ax_roundtrip` | M | fixture instável → servir páginas locais |
| P3-11 | Perf + limites | `benches/ax.rs`, `MAX_AX_NODES/BYTES` | P3-05 | p95 <500 ms para 5k nós em loopback; estouro → `ResourceExhausted` | `cargo bench -p browse-page ax` | S | OOM em página grande → cap antes de serializar |

## 7. Fase 4 — Flare (HITL)

| ID | Tarefa | Escopo | Deps | Aceite verificável | Teste | E | Risco/gatilho |
|---|---|---|---|---|---|---|---|
| P4-01 | Estado `PausedForHuman` por Raptor | `rowser-raptor/src/state.rs`, `actor.rs` | P1-06,P1-07 | só o Raptor pausa; irmãos do Hunt seguem; retoma por `oneshot`; sem lock global na pausa | `T1 rowser-raptor paused` | M | pausa global acidental → teste 3 Raptors |
| P4-02 | Token single-use TTL | `rowser-flare/src/token.rs` | P1-06 | HMAC bind `raptor_id/tab/origin/exp`; replay 403; expirado fecha; mesmo padrão do capability v1 | `T1 rowser-flare token` | M | replay após restart → cache persistido ou TTL curto |
| P4-03 | Ciclo de vida do túnel | `rowser-flare/src/tunnel.rs` | P4-02 | `DropGuard` destrói no resolve/timeout/drop; sem stream órfão | `T1 rowser-flare tunnel` | M | túnel sobrevive ao crash → reaper por TTL |
| P4-04 | Transporte atual + guarda B10 | `browse-relay/src/handoff.rs`, `browse-capture` stream | P4-03 | reusa stream existente; recusa captura com senha revelada; nenhum código/captcha em texto | `T1 browse-relay flare_stream` | M | WebRTC depois; não bloquear a fase |
| P4-05 | Tool `request_flare` | `browse-relay/src/tools.rs`, `surface.rs` | P4-01,P4-04 | retorna `{outcome: resumed/timeout/cancelled}`; aba inexistente/HITL duplicado → erro; irmãos intactos | `T1 browse-relay request_flare` | M | troca de `handoff` quebra automação → dual-name |
| P4-06 | Auditoria | `rowser-flare/src/audit.rs` | P4-05 | linha por abrir/resolver/expirar com `raptor_id`,`hunt_id`,`origin`,`ttl`,`outcome`; sem segredo/código | `T1 rowser-flare audit` | S | PII em log → campos fechados |
| P4-07 | Testes de concorrência e TTL | `tests/flare_concurrency.rs` | P4-05 | `tokio::time::pause` cobre TTL; 3 Raptors: A em Flare, B/C completam; failpoint de queda do túnel | `T1 rowser-flare flare_concurrency` | M | flakiness de tempo → tempo virtual |
| P4-08 | WebRTC/QUIC (deferido) | `rowser-flare/src/transport/` atrás de trait | P4-07 | só com gatilho: latência/qualidade do stream atual reprovada com medição | — | L | não iniciar sem medição; manter trait |

> **Estado medido 2026-12-15 (p4-relay `8304a9c`, p4-core `00ddb3e`, p4-acceptance `b19010c`):**
> P4-01..P4-07 base entregues no crate/relay; **P4-04** B10 no stream (`FrameGate`); **P4-05**
> `request_flare` unificado ao `HumanControl` (`FlareActor`); **P4-06** `EventLog` integrado +
> `PauseJournal` metadata-only; **P4-07** concorrência/TTL virtual + renovação single-use do
> token em `Paused` expirado; gate de pausa no dispatch, no driver e no `check_lease` do
> `execute` aninhado; reaper durável + reconciliação de terminal. **P4-08 WebRTC/QUIC não
> iniciado** (só ADR-2). Evidência em [`FLARE-AUDIT-TUNNEL.md`](FLARE-AUDIT-TUNNEL.md) §8/§8.8.
> §12-4 medido tecnicamente com ressalvas; aceite formal = operador.

## 8. Fase 5 — Vault

| ID | Tarefa | Escopo | Deps | Aceite verificável | Teste | E | Risco/gatilho |
|---|---|---|---|---|---|---|---|
| P5-01 | Crate + parser `vault://` | crate `rowser-vault`: `src/ref.rs`, `resolver.rs` | — | `SecretRef` tipado; paths `browser/*`,`pii/*` preservados; proptest/fuzz do parser | `T1 rowser-vault secret_ref` | M | path novo quebra painel → manter formato canônico |
| P5-02 | Cliente OpenBao KV v2 | `src/openbao.rs` | P5-01 | reusa adapter atual; origem fora do ref → 403; timeout/backoff; `VaultUnavailable` sem vazar conexão | `T1 rowser-vault openbao` | M | cofre fora → erro tipado, **nunca** fallback env/plaintext |
| P5-03 | `SecretValue` com zeroize | `src/secret.rs` | P5-01 | `secrecy`+`zeroize`; sem `Debug`/`Display`/`Clone` implícito; teste de redaction de `tracing` | `T1 rowser-vault secret` | S | valor em panic/Debug → tipo não implementa |
| P5-04 | Capability + lease + replay no crate | `src/capability.rs`, `lease.rs` | P5-01 | mint 200 / sem capability 403 / replay 403 / origin errado 403; lease `write/all`; dual-path com relay atual | `T1 rowser-vault capability` | L | quebrar fill vivo → feature flag e paridade 1:1 |
| P5-05 | Fill cego dentro do Raptor | `rowser-vault/src/fill.rs`, `browse-page/src/secret.rs` | P1-06,P5-03,P5-04 | `Runtime.callFunctionOn`/`Input.insertText`; retorno só `[hidden: N]`; recheck TOCTOU frame/generation; resolve 1× | `T1 rowser-vault blind_fill` | M | valor em main world → isolated world + registry |
| P5-06 | TOTP RFC 6238 | `src/totp.rs` | P5-01 | vetores do RFC passam; skew aceito; código single-use; relógio monotônico | `T1 rowser-vault totp` | M | MSRV da crate `totp-rs` → validar antes |
| P5-07 | OTP IMAP/webhook | `src/otp/imap.rs`, `webhook.rs` | P5-06 | resolve OTP **antes** de abrir Flare; timeout/erro tipado; credencial de mailbox via `vault://` | `T1 rowser-vault otp` | L | credencial humana → gate `handoff`, nunca chat |
| P5-08 | Tool `vault_fill` (dual-name) + `proxyRef` | `browse-relay/src/tools.rs`, `schemas.rs` | P5-05 | alias de `fill_secret`; `proxyRef` resolve credencial de proxy (nunca na URL/log) | `T1 browse-relay vault_fill` | M | superfície MCP → doc + dual-name |
| P5-09 | Registry por Raptor + restart | `browse-core/src/registry.rs` | P5-03 | registry por aba/Raptor zeroizado no drop; decisão de durabilidade registrada (perda em restart = risco aceito) | `T1 browse-core registry_zeroize` | M | restart perde registry → documentar janela |
| P5-10 | Auditoria com ids Swarm | `browse-relay/src/log.rs`, `rowser-vault/src/audit.rs` | P5-04 | `raptor_id/session_id/hunt_id/imprint_id` em toda linha; `jti_hash` no mint; sem valor | `T1 browse-relay audit_ids` | S | log de fill com ref → só hash |

> **Estado medido 2026-12-15 (p5-vault `2f05c8d`, p5-wiring `0c1df3b`):** P5-09/P5-10 **ligados
> no caminho vivo** pelo p5-wiring: `ScopedSecretRegistry` por aba com zeroize/quotas/B10/formas
> (implementação em `rowser-vault`, não em `browse-core/src/registry.rs` como o ROADMAP previa —
> divergência registrada) e `VaultAuditRecord` emitido no dispatch por desfecho de fill/TOTP, com
> ids derivados do contexto e `tab_hash`, sem valor. **Residuais:** G1-a/b/c (chave Raptor fixa
> `"tab"`, cópias `String` transitórias, clear só em alguns caminhos) e G2-a/b/c (`jti_hash`
> omitido no fill, `hunt_id`/`imprint_id` dependem dos args, calls internas do `execute` sem
> linha) em [`VAULT-AUDIT.md`](VAULT-AUDIT.md) §6. P5-07/P5-08 **parked**; Fase 5 **não**
> declarada fechada.
>
> **Atualização p5-docs 2026-12-15 (Fase 5; supersede os residuais citados acima):**
> `p5-residual` (`eb72999`, merge `f800243`) fechou **G1-a/b/c e G2-a/b/c com
> limites honestos** (Raptor real/`clear_raptor`/clear paths, `jti_hash`,
> proveniência Swarm, audit do `execute` interno, `reason` estrutural);
> `p5-otp` (`4bccc44`) entregou OTP IMAP/webhook crate-level (mailbox real =
> `handoff` parked); `p5-openbao` (`1330317`, merge `8100619`) provou OpenBao
> fora → `VaultUnavailable` ponta-a-ponta em fake loopback (resolver opt-in,
> sem OpenBao real). **§12-5 medido tecnicamente com ressalvas; aceite formal
> = operador; Fase 5 não declarada fechada.** Gate final da fase no §12 (slot
> do orquestrador). P5-08 `proxyRef` fail-closed segue parked; P6-03 intocado.

## 9. Fase 6 — Engine (só com gatilho)

| ID | Tarefa | Escopo | Deps | Aceite verificável | Teste | E | Risco/gatilho |
|---|---|---|---|---|---|---|---|
| P6-01 | Medir tells CDP/headless | `tests/detection_matrix.rs`, doc | fases 1–5 em produção | % de sessões bloqueadas por tell CDP/headless; Raptors/host atingível no orçamento | execução medida + relatório | M | número sem corpus → amostra ≥200 sessões |
| P6-02 | Spike CEF vs `//content` | doc `docs/rowser/ENGINE-EVAL.md` | P6-01 | custo (build, CI, FTE, binário, licença) dos dois caminhos | revisão doc | M | CEF resolve 80% → não construir Chromium |
| P6-03 | Go/no-go do operador | doc + handoff | P6-02 | 3 gatilhos do `ARCHITECTURE.md` §4 todos satisfeitos e assinados | decisão registrada | S | **sem decisão, fase 6 não começa** |
| P6-04 | Scaffold `//rowser` + `cxx::bridge` mínimo | `BUILD.gn`, `core/`, `rust/rowser-ffi` | P6-03 | hello-world bidirecional compila; `unsafe` só no `rowser-ffi` com safety comment | build GN + gtest | L | checkout ≥100 GB, build 45–120 min |
| P6-05 | `ContentEngine` atrás de `trait Engine` | `browser/`, `core/`, `rowser-pack` | P6-04 | paridade de comportamento com `CdpEngine` nos testes de conformidade | suíte de conformidade | L | acoplar fases 1–5 ao cxx → proibido |

> **Estado medido 2026-12-15 (Wave 1 integrada @ `b6398f3`; detalhe em
> [`P6-ENGINE.md`](P6-ENGINE.md)):** **P6-01 feito com ressalva** — 216 sessões,
> 40,1% bloqueado (21 com status 200/202 via marcadores), mas nenhum tell
> discrimina bloqueio (`webdriver`/UA headless/tela 800×600/WebGL ausente em
> 202/202, ok e blocked iguais) ⇒ atribuição a tells **não provada**; capacidade
> PSS p50 ~231 MB/p95 ~372 MB por Raptor, teto prático do cgroup de pids ~6
> (seguro medido 4), por memória 22 (8 GB)/81 (25% do disponível) ⇒ >100/host
> **não demonstrado**. **P6-02 feito como avaliação** — CEF `156.0.35+…8078.149`
> prebuilt baixado (537.910.176 B, SHA1 do índice confere), extraído ~3,2 GiB,
> wrapper 179/179 em 19,0 s; **recomendado, não preterido** (letra do §12-6 não
> cumprida); nenhum binário CEF executado, sem build CMake (host sem
> cmake/ninja/gtk-dev) e sem checkout/build Chromium. **P6-03 registrado** —
> diretiva do operador de 2026-12-15 ~21:25 UTC para executar a Fase 6; **não**
> declara os 3 gatilhos satisfeitos/assinados nem aceite formal (gatilho 1 sem
> requisito impossível provado; gatilho 2 sem atribuição a tells; gatilho 3
> staffing ≥2 trimestres sem evidência nas lanes). **P6-04 parcial honesto** —
> scaffold `engine/**` reproduzível + bridge `cxx` hello-world bidirecional
> **5/5 standalone**; **sem** checkout/build Chromium (inviável no host: sem
> depot_tools/gn/clang, load 25–31; custo citado ≥100 GB/45–120 min), `BUILD.gn`
> nunca passou por `gn gen`; Path B (hospedeiro CEF) é o recomendado pelo P6-02.
> **P6-05 (Wave 1) feito como fronteira** — crate `rowser-engine` com
> `trait Engine`, `CdpEngine` real, `ContentEngine` **seam fail-closed**
> (`linked_backend=None`, sem FFI), suíte de conformidade Memory×Cdp e rollback
> de seleção provados no nível do trait (**17 testes**).
> **P6-05b feito como contrato sobre host double** (commit `46f4406`, integrada
> @ `2716885`; detalhe em [`P6-ENGINE.md`](P6-ENGINE.md) §6) — `ContentEngine`
> dirige **host process separado** por JSONL fechado v1 (`HostBackend`;
> `HostOp` Hello/OpenTab/AttachTab/Tabs/CloseTab/Navigate/Act/Read/
> AxSnapshot/Shutdown), `EngineConfig.content_host` presente e
> `rollback()` zerando `content_host: None`; crate **26 passed/0 failed**
> (lib 6, `conformance_cdp` 4 Chrome real, `conformance_memory` 2,
> `content_host` 9, `selection` 5). **Paridade = contrato de fronteira**
> (checks idênticos ×`CdpEngine`) contra **host double em memória** —
> `capture()` ausente, AX/act/navegação do double, **sem** runtime CEF/
> Chromium real nem paridade de renderização/JS. **Rollback provado**
> com tripwire de processo + Chrome real (host roda na seleção content,
> não roda após rollback). Bridge `cxx` re-medida **5/5 standalone, não
> ligada** ao workspace (sem `cxx` no `Cargo.lock`; fases 1–5 intocadas).
> Nenhuma promessa de `//content`/CEF sem evidência (C9): `//content` não foi
> construído, o CEF não rodou e nenhum host C++ foi construído.

## 10. Ordem de execução / ondas

Dependência macro: `P0-R3/R4` → `P1-01` → `P1-02/P1-03/P1-10` → `P1-05/P1-06` → `P1-07` →
`P1-08/P1-09` → `P1-12/P1-13`. Fase 2 depois de `P1-06`. Fase 3 independente (só `P3-01`).
Fase 4 depois de `P1-07`. Fase 5 pode começar em paralelo a partir de `P5-01`. Fase 6 só pós-gate.

| Onda | Lanes paralelas | Pré-requisito | Observação |
|---|---|---|---|
| W0 | P0-R1, P0-R3, P0-R4, P1-11 | — | P1-11 é spike read-only; P0-R4 em branch próprio |
| W1 | P1-01, P3-01, P5-01, P2-01 | W0 | P3/P5 não dependem do driver browser-level |
| W2 | P1-02, P1-03, P3-02, P5-02/P5-03, P2-02 | W1 | máx. 4 lanes pesadas (Chrome real conta como pesada) |
| W3 | P1-05, P1-06, P1-10, P3-03/P3-04, P2-05 | W2 | P1-06 é o gargalo do produto |
| W4 | P1-07, P1-12, P3-05/P3-06, P2-03/P2-06 | W3 | — |
| W5 | P1-08, P1-09, P1-13, P3-07/P3-08, P2-07 | W4 | P1-09 e P2-07 exigem Raptor ator estável |
| W6 | P1-12 (soak final), P3-09/P3-10, P2-08/P2-09, P4-01/P4-02 | W5 | — |
| W7 | P4-03..P4-07, P5-04/P5-05, P2-10 | W6 | P5-04 é o maior risco de regressão |
| W8 | P5-06..P5-10, P4-08 (só com gatilho) | W7 | — |

Regras de onda:
- **Chrome real obrigatório:** P1-01..P1-12, P2-02..P2-10, P3-01..P3-11, P4-04..P4-07, P5-05/P5-08.
  Só unit/proptest pode rodar sem Chrome; skip de Chrome não conta como gate de fase.
- **Handoff humano:** P4-04/P4-05 (captcha/2FA real), P5-07 (credencial de mailbox), P6-03
  (decisão), P0-R2 (org). Nunca pedir valor por chat; usar `handoff`/painel.
- **Isolamento:** cada lane em `/tmp/opencode/rowser-<lane>` + `CARGO_TARGET_DIR` próprio;
  watchdog `parallel-work-watchdog-1m` é a proteção padrão (≤4 pesadas, 8 GB cgroup).
- **Sem commit/push/merge** por subagente, salvo lane que possui esse passo e autorização explícita.

## 11. Gates por PR/branch

Checklist mínimo (todas as caixas antes de pedir review):

- [ ] `F` sem diff.
- [ ] `G1` = 0 warnings no escopo tocado (workspace inteiro antes de merge em `main`).
- [ ] `G2` verde com Chrome real pinado; `--test-threads=1`; nenhum `no Chromium found`/skip novo.
- [ ] `cargo doc --workspace --no-deps` sem warnings (crates públicas novas).
- [ ] Teste novo cobre o aceite da tarefa (nome do teste citado no PR).
- [ ] `git diff` sem segredo/PII: nenhum valor, cookie, header `Authorization`, código TOTP, URL com
  credencial; `vault://` só como ref.
- [ ] Nada tocado em: `/root/.local/bin/{ephemeral-browse,rowser}`, `opencode.json` (global/projeto),
  relay `:19988`, OpenBao (`browser/*`,`pii/*`), painel, Chrome/perfil do operador.
- [ ] Sem `--no-sandbox` fora de harness de teste; CDP só loopback/UDS + auth local.
- [ ] Sem `unsafe` novo fora de `rowser-ffi` (fase 6); `#![deny(unsafe_code)]` preservado.
- [ ] Sem `unwrap`/`expect`/`todo!`/`unimplemented!` em caminho de produção; `#[expect(..., reason)]`
  em vez de `#[allow]`.
- [ ] Canais limitados; nenhum `unbounded_channel` para evento de browser.
- [ ] Docs atualizados quando a superfície muda: `ARCHITECTURE.md`, `TOOLS.md`, `MCP.md`, `SECURITY.md`.
- [ ] Branch/worktree em `/tmp/opencode`, base SHA registrada no handoff; PR descreve rollback.

## 12. Pronto por fase (mensurável)

| Fase | Pronto quando (todos) |
|---|---|
| **0** | PR mergeado; `G1`+`G2` verdes; `rowser --version` = `0.4.0`; `ephemeral-browse` alias funciona; 35 tools MCP inalteradas; `rowser update` sem `OPENCODE_BROWSER_RELEASE_SERVICE` não faz rede; relay vivo mesmo pid/porta/config; P0-R3 fechado |
| **1** | 2 Raptors sem cookie/localStorage/sessionStorage/IndexedDB compartilhado; egress IP distinto medido + 407 autenticado (HTTP e HTTPS `CONNECT`); bypass honrado; 100 create/dispose sem crescer `Target.getTargets`; crash do browser → Raptors `Failed` e reposição; Hunt de 8 sincroniza na barreira (p95 scheduling <50 ms); `spawn_raptor`/`hunt` registradas; zero segredo em log |
| **2** | `imprint_save` grava só ciphertext+sha256 (varredura = 0 plaintext); chave/AAD errados falham; cookie CHIPS preservado e expirado descartado; IndexedDB completo ou `PartialCapture` explícito; `imprint_clone` produz ≥2 Raptors logados e isolados, fonte imutável; `MAX_IMPRINT_BYTES` enforçado; 100 clones com RSS flat ±5% e sem fd leak |
| **3** | mediana ≥80% menos tokens que HTML em corpus ≥10 páginas; round-trip ≥95% dos nós acionáveis; poda nunca remove foco/role/nome (proptest); p95 <500 ms para 5k nós; senha/segredo nunca em claro; `snapshot` atual byte-idêntico em `mode:"aria"`; OOPIF coberto ou limitação documentada |
| **4** | Hunt de 3: A em Flare, B/C completam, A retoma e completa; token replay/expirado/origem-trocada = 403/fecha; túnel destruído no resolve/timeout/drop; `clippy await_holding_lock` limpo; auditoria completa sem segredo/código |
| **5** | `vault_fill` cego continua (capability/replay/lease provados); TOTP passa vetores RFC 6238 e não reutiliza código; OTP resolve antes do Flare; `SecretValue` zeroiza no drop; zero segredo em log/panic/`Debug`/resposta MCP; OpenBao fora → `VaultUnavailable` com backoff |
| **6** | 3 gatilhos do `ARCHITECTURE.md` §4 satisfeitos e assinados; CEF avaliado e preterido com números; bridge mínima compila; `ContentEngine` com paridade de conformidade; rollback para `CdpEngine` provado |

### Avaliação honesta (Fase 1 @ `9bef366`, Fase 2 @ `3e09994`; Fases 0/3–6 no estado abaixo)

Nenhuma fase 0–6 é declarada fechada sem todos os itens medidos. Histórico @ `eee9661`
mantido por supersessão datada acima; esta avaliação supersede soak/§12 daquela rodada:

| Fase | Avaliação honesta |
|---|---|
| **0** | **Não declarada fechada:** P0-R3 fechado e superfície intacta medidos, mas o critério exige PR mergeado (P0-R1) e gate de org (P0-R2) — ambos **gate do operador, pendentes**. Estado 2026-12-15: PR local pronto e **parked** (`/var/tmp/fefo/ephemeral/rowser-20261215/phase2/p0-r1/P0-R1-PR.md`); neste branch `cargo fmt --check` **FAIL** (4713 hunks/161 arquivos — a config/reformat P0-R4 só existe na integração), G1 cache e G2 829/0/1; alvo medido: `main` futuro repo `rowser` (limpo por construção) vs `dev` (2 conflitos) vs `ephemeral-v1` (merge limpo local; remoto `168539e` à frente → fetch antes). P0-R2 (org/visibilidade/licença) registrado **parked** (`P0-R2-GATE.md`). |
| **1** | **Critérios §12 medidos atendidos tecnicamente @ `9bef366`** (aceite formal das ressalvas = operador, abaixo): 2 Raptors sem cookie/localStorage/sessionStorage/IndexedDB compartilhado (processo-por-Raptor; IDB via `PartialCapture` é Fase 2); egress IP distinto medido + bypass honrado + WebRTC via tool ([`EGRESS-MEASUREMENTS.md`](EGRESS-MEASUREMENTS.md)); **407 autenticado via tool FECHADO** HTTP+CONNECT (`a373bc7`: HTTP `proxied-ok`, CONNECT túnel bytes>0); 100 create/dispose sem crescer `Target.getTargets` (100 targets antigo válido + 100 browser-contexts `browser_context_lifecycle` 512 ms baselines flat, 2 contexts isolam cookies/storage); crash → `Failed` + reposição (`hunt_kill_supervisor` teste único, ≤1× `CollectAll`, cleanup 0); Hunt8 sincroniza na barreira p95 ~0,9–1,2 ms fake (<50 ms); `spawn_raptor`/`hunt` registradas; **soak 1 h medido** (requested=3600s elapsed=3600,16957s hunts=485524 tasks=3884192 factory_calls_delta=3884192 RSS 5500→5108 kB delta -392 slope -0,1 kB/s allowed +8192 fds 10→10 threads 6→6 zombie_children 0→0; 7 passed finished 3601,68s EXIT:0, `p1-soak-ext-3600s.log`; 300 s anterior slope 0,63 kB/s); zero segredo em log (telemetria metadata-only/P0-R3/LA-P0); gate workspace final EXIT 0 **1094 passed/0 failed/2 ignored** (`int-workspace-test8.log`); fmt/clippy 0; LA-P0 aplicado (`c00ac0f`). **Ressalvas honestas p/ aceite formal do operador:** (i) egress público/STUN público/DNS leak formal **não medidos** — evidência é local via tool (127.0.0.1/127.0.0.2, STUN local); (ii) HTTPS CONNECT autenticado tem túnel provado mas página TLS não carrega sem flag insegura (cert self-signed do stub); (iii) capability-mint falha fechado no path `proxyRef` (binding `https://proxy.invalid`); (iv) SOCKS5/Digest/NTLM auth não medidos; sessão filha best-effort; (v) 100 browser-contexts é browser-level dentro do processo do Raptor ≠ processo-por-Raptor — relay/extensão segue sem `createBrowserContext` ([`CDP-LIMITS.md`](CDP-LIMITS.md)). Gates do operador parked: P0-R1/P0-R2/P6-03 (não iniciar Fase 6). Fase 2 é a próxima (`PHASE-2-HANDOFF.md`; backlog §5/§10). |
| **2** | **Critérios §12 medidos atendidos tecnicamente @ `3e09994`** (aceite formal das ressalvas = operador): gate final **F 0, G1 0, G2 1171 passed/0 failed/2 ignored** (89 blocos, EXIT 0; delta +77 passed/+16 blocos vs Fase 1, ignored igual), doc EXIT 0 (11 warnings pré-existentes fora das crates novas), scan segredo/PII do diff = 0 hits reais; relay vivo pid 558 intacto. Por critério: (1) só ciphertext+sha256/0 plaintext (`crypto.rs:41`, `store.rs:66`, canário no soak); (2) chave/AAD errados falham (`crypto.rs:55,62`, `store.rs:95`); (3) CHIPS preservado e expirado descartado (`cookies.rs:17,44`, `imprint_clone_hardening.rs:206,259`, Chrome real `imprint_capture_e2e.rs:103`); (4) IDB pela **cláusula alternativa** `PartialCapture` explícito (`idb.rs:7`; IDB real não capturado por desenho); (5) clone ≥2 Raptors logados/isolados/fonte imutável (`rowse_e2e` real + `imprint_clone_hardening.rs`); (6) `MAX_IMPRINT_BYTES`/`MAX_IMPRINT_ENTRIES`/`MAX_STORAGE_BYTES`→`ResourceExhausted` (`envelope.rs:83`, `store.rs:131`, `web_storage.rs:35`); (7) soak 100 clones RSS 29976→30320 kB (+344, +1,1%, banda ±5%), fds 15→15, 100 clones verificados (`imprint_clone_soak.rs:436`). Crate `rowser-imprint` extraído (`ad8a562`, 45 testes com profile-copy), relay wired (`f0508b3`), P2-10 profile-copy crate (`8092ccb`, 9 testes com Chrome real; **relay não consome**). **Ressalvas p/ aceite/stress/produto:** IDB só parcial declarado; CHIPS provado em loopback http (HTTPS produção não medido); soak depende de tunables glibc e mede o relay, não o Chrome; profile-copy não wired; chave só via env (sem KMS/rotação); `expect` novo em `rowser-flare/src/audit.rs:177`. Gaps completos em [`IMPRINT.md`](IMPRINT.md) §7 e [`IMPRINT-PROFILE-COPY.md`](IMPRINT-PROFILE-COPY.md). |
| **3** | **Critérios §12-3 medidos atendidos tecnicamente @ `803902f` (2026-12-15); aceite formal = operador.** Por critério [E]: (1) mediana **92,30%** ≥80% em corpus de **12** páginas reais (`o200k_base`, alvo provisório; `token_budget` revalidado pós-merge; 4/12 páginas individuais <80% e viés de corpus documentados); (2) round-trip **58/58 = 100%** ≥95% dos nós acionáveis (16 roles, denominador contado, fixture loopback); (3) poda nunca remove foco/role/nome — proptest determinístico 300 árvores (`ax_props` 2 testes); (4) p95 **375 ms** <500 ms para 5k nós em build O2 (re-run do gate final `803902f`: **462 ms**, p50 381/max 492, n=30; `613 ms` em debug, piso Chrome/parse CDP); (5) senha/segredo nunca em claro (`value` nem coletado; descendentes de valor podados; canários); (6) `snapshot` atual **byte-idêntico** em `mode:"aria"`; (7) OOPIF **limitação medida e documentada** (iframe same-origin fora do AX principal; snapshot/aria alcançam). SoM P3-08: 6 testes `som` (5 em Chrome) + 72 lib com B10 antes da captura. **Gate final @ `803902f`:** F 0; G1 workspace `-D warnings` 0; G2 workspace **1218 passed / 0 failed / 2 ignored** (88 binários + 14 doc-tests; EXIT 0, Chrome pinado, `--test-threads=1`; +47 vs Fase 2); `cargo doc --workspace --no-deps --locked` 0 (11 warnings pré-existentes); `cargo bench --bench ax` p95 8,01 ms; scan segredo/PII do diff 0 hits reais; logs `/tmp/opencode/final-gate-p3/logs/`. **Ressalvas honestas:** corpus de 1 dia/HTML estático, tokenizer alvo provisório (`chars/4` erra 42,88% no AX → LA-P1-03 disparado), round-trip em fixture benigna sem re-render, p95 debug >500, SoM sem p95 de latência, OOPIF não coberto. Detalhe completo em [`PERCEPTION.md`](PERCEPTION.md). |
| **4** | **Critérios §12-4 medidos tecnicamente com ressalvas (2026-12-15); aceite formal = operador; NÃO declarada fechada.** Os 4 testes formais de `p4-acceptance` (`b19010c`, `flare_acceptance.rs`, **4 passed/0 failed**, 6 runs verdes na versão final) cobrem: (1) **Hunt de 3** `hunt_of_three_a_flare_b_c_complete_a_resumes` — A em lease `paused`/`agent_paused`, `eval` em A recusado `paused_for_human` sem chegar ao Chrome (canário nulo), B/C completam, release real → `resumed` e A completa, audit `opened/paused/resumed` sem capability, cleanup 0 Chrome; **Chrome real** (3 Raptors do mesmo relay); (2) **token replay/expirado/origem-trocada** `token_replay_expired_wrong_origin_rejected` — crate + WS loopback real, conexão fechada, wrong scope não gasta `jti`, código digitado chega no injector e não na auditoria; (3) **túnel** `tunnel_destroyed_on_resolve_timeout_drop` — resolve/timeout/drops/`reap_expired` fecham e o registry zera, journal limpo, audit `resumed/timed_out/closed` sem token; (4) **auditoria** `audit_complete_without_secret_or_code` — 7 campos fechados nas duas trilhas, eventos completos, tokens/`jti` ausentes; (5) **`clippy await_holding_lock`** limpo (G1 0). **Gate final @ `bfc1628`:** F 0; G1 clippy workspace `-D warnings` 0; G2 workspace `--test-threads=1` Chrome pinado **1228 passed / 0 failed / 2 ignored** (91 binários + 14 doc-tests; EXIT 0; +10 vs Fase 3 `1218`); `cargo doc --workspace --no-deps --locked` 0 (11 warnings pré-existentes); scan segredo/PII do diff 0 hits reais; logs `/tmp/opencode/final-gate-p4/logs/`; relay pid 558 intacto. **Gate de pausa:** fechado no dispatch (`8304a9c`), no `GuardedTabDriver::protocol_send`/`check_paused` e no `RelayBrowser::check_lease` do `execute` aninhado (`00ddb3e`; `nested_execute_gate`/`protocol_send_gate` Chrome real). **TTL token×pausa:** mitigado por renovação single-use no `take_over` em `Paused` expirado (`view:"renewed"`/`token_renewed`, supersede, OOB; deadline da pausa intocado). **Reconcile:** terminal verdadeiro uma vez nas duas trilhas. **Ressalvas:** card in-tab do `request_flare` não exercitado em headless; Hunt de 3 = 3 Raptors do mesmo relay (o scheduler `hunt` cria os próprios); `execute` real não linkado nos testes do relay (seam provado); túnel do aceite usa deadline real de 50 ms; `foreground`/`bringToFront` fora do `check_lease`; chave/replay em memória, journal local single-host, sink de audit externo inexistente; WebRTC/QUIC **não iniciado** (só ADR-2); G2 workspace final no orquestrador. Detalhe em [`FLARE-AUDIT-TUNNEL.md`](FLARE-AUDIT-TUNNEL.md) §8/§8.8. |
| **5** | **§12-5 medido tecnicamente com ressalvas (2026-12-15); aceite formal = operador; NÃO declarada fechada.** Evidência das lanes (totais dos reports, cada um no seu target): `p5-residual` `eb72999` — `rowser-vault` 63/0; relay vault/audit/rowse_tools/vault_residual 33/0; `rowse_e2e` 1/0 Chrome; `browse-page --lib` 116/0; `browse-core` 20/0; `browse-script` 19/0; `browse-relay --lib` 220/1 ignored; F/G1 0. `p5-otp` `4bccc44` — `rowser-vault` 89/0 (+28 OTP); F/G1 0. `p5-openbao` `1330317` (merge `8100619`) — `vault_unavailable` 5/0; `audit_ids` 4/0; `vault_wiring` 2/0; F/G1 0. `p5-wiring` `0c1df3b` — `vault_wiring` 2, `audit_ids` 4, `rowse_tools` 22, `rowse_e2e` 1, `browse-page --lib` 114. `p5-vault` `2f05c8d` — `rowser-vault` 61, `audit_ids` 4. Por critério: (1) fill cego/capability/replay/lease continuam provados (suítes acima; nada removido); (2) TOTP RFC 6238 e single-use/replay provados no crate (6 `rfc6238`, P5-06); (3) OTP resolve antes do Flare via `resolve_before_flare` provado em fake/mock (`otp_resolve` 5) — **wiring no `request_flare` não feito** (API/doc; mailbox real = `handoff` parked); (4) `SecretValue` zeroiza no drop e o registry vivo é zeroizing com clear paths; (5) zero segredo em log/panic/`Debug`/resposta MCP — canário ausente nas linhas `vault_audit`, no resolver/OTP e no fill (limites: `values()` cópia clara, cópia transitória `read_kv_text`); (6) OpenBao fora → `VaultUnavailable` com backoff ponta-a-ponta **em fake loopback** (`vault_unavailable` 5/0), sem OpenBao real. **Gate final @ `071aa87`** (target novo `/tmp/opencode/target-final5`; logs `/tmp/opencode/final-gate-p5/logs/`; attempt 1 preservado em `logs-attempt1/` com flake de timing em `browse-capture` `live_capture_tools` sob loadavg ~34, retry isolado 1/0 e attempt 2 completo EXIT 0): **F 0; G1 clippy workspace `-D warnings` 0; G2 workspace `--test-threads=1` Chrome pinado EXIT 0, 1273 passed / 0 failed / 2 ignored** (97 binários + 14 doc-tests; 111 blocos; +45 passed/+6 binários vs Fase 4 `1228`; zero `FAILED/panicked/no Chromium found/skipping`; `mcp_tools_list_counts_are_measured_per_surface_and_labs` ok = 35/36 OFF e 46/47 ON intactas; `vault_unavailable` 5/0, `vault_wiring` 3/0, `vault_residual` 3/0, `audit_ids` 5/0, `otp_*` 17/0, `rowse_e2e` 1/0 Chrome); `cargo doc --workspace --no-deps --locked` 0 com **13 warnings** (11 pré-existentes + 2 novos links privados `REGISTRY_RAPTOR_SCOPE` em doc de `browse-core`; não fatais); scan segredo/PII do diff `6956257..071aa87` 0 hits reais; relay vivo pid 558 intacto. **Ressalvas:** P5-07 mailbox real/`handoff` + TLS IMAP injetável; P5-08 `proxyRef` fail-closed parked; OpenBao resolver não instalado por default/sem TLS real; `jti_hash` só com payload legível; proveniência de hunt sem teste nomeado fora de Chrome; cadeia do fill provada em partes (sem e2e Chrome de fill por fixture http); durabilidade memória; hash 16 hex = correlação, não autenticação. Detalhe em [`VAULT-AUDIT.md`](VAULT-AUDIT.md) e [`OTP.md`](OTP.md). |
| **6** | **§12-6 NÃO fechado (2026-12-15, Wave 1 @ `b6398f3` + `p6-05b` @ `2716885`); aceite formal = operador; Fase 6 não declarada fechada.** P6-03 **registrado** (diretiva do operador ~21:25 UTC para executar a fase) ≠ 3 gatilhos satisfeitos/assinados: (1) requisito impossível via CDP **não provado**; (2) **40,1% bloqueado** medido em 216 sessões ([`P6-01-CORPUS.md`](P6-01-CORPUS.md)), mas atribuição a tells **não provada** (egresso único, mesmos tells em ok×blocked) e **>100 Raptors/host não demonstrado** (cgroup de pids ~6/teto seguro 4; por memória 22–81) ⇒ gatilho indefinido, não satisfeito; (3) staffing senior+build/QA ≥2 trimestres **sem evidência** nas lanes. **CEF avaliado com números e recomendado, não preterido** — pela letra do critério o item não se cumpre (falta interpretação do operador ou emenda do critério); CEF prebuilt medido (`156.0.35+…8078.149`, wrapper 179/179 em 19,0 s) **sem runtime executado** ([`ENGINE-EVAL.md`](ENGINE-EVAL.md)). **Bridge mínima:** só hello-world `cxx` standalone 5/5 (`engine/rust/rowser-ffi`, P6-04; re-medido 5/5 pela `p6-05b`, **não ligado** ao workspace — sem `cxx` no `Cargo.lock`) — **sem** checkout/`gn gen`/build Chromium nem host CEF real (inviável no host; nenhum host C++ construído). **`ContentEngine` com paridade: parcial de contrato, não de browser** — `p6-05b` (`46f4406`, @ `2716885`): host process por JSONL v1 (`HostBackend`), mesma suíte ×`CdpEngine` com checks idênticos e rollback com tripwire+Chrome provados (crate **26 testes**: lib 6, `conformance_cdp` 4, `conformance_memory` 2, `content_host` 9, `selection` 5) — mas o host é **double em memória** (`capture()` ausente; AX/act/navegação do double), **sem** backend CEF/Chromium real medido (sem renderização/JS/RSS/tells). **Rollback:** provado no escopo medido (default `Cdp`; `rollback()` zera `content_host`; tripwire não roda pós-rollback); com host real, junto com a paridade. Tabela completa em [`P6-ENGINE.md`](P6-ENGINE.md) §7. Desfecho = `PHASE-6-CONTINUE.md` (orquestrador); Fase 7 não inicia sem decisão. |

## 13. Riscos transversais e gatilhos de parada

| Risco | Sinal | Ação |
|---|---|---|
| CDP instável entre versões | teste de conformidade falha após bump | pinar Chrome + `browser_protocol.json`; não atualizar no meio de fase |
| `proxyServer` ignorado / vaza WebRTC-DNS | egress IP igual entre contextos, ou IP real em teste de leak | ativar trilha 1a (P1-05/P2-10); registrar no doc |
| Extensão 0.3.1 não roda em contexto off-the-record | Raptor sem capa da extensão | decidir: pool headless próprio (rota atual) ou contexto com extensão |
| IndexedDB incompleto | restore perde sessão | `PartialCapture` explícito + P2-10 |
| Vazamento de contexto/processo | `Target.getTargets` cresce, fds sobem | failpoint + reaper; bloquear merge |
| Regressão de segurança no fill | valor em log/snapshot/resposta | gate de redaction; reverter PR |
| Custo de hospedagem | >orçamento por Raptor | medir RSS real na fase 1 antes de dimensionar host |
| Fase 6 por entusiasmo | PR de C++/`//content` sem evidência §12-6 | bloquear: P6-03 está registrado como diretiva para executar a fase, mas `//content`/CEF só com evidência medida (C9) — ver [`P6-ENGINE.md`](P6-ENGINE.md) §7 |

## 14. Fase 7 — HumanControl / Flare Handoff (produto)

> Camada de produto sobre a fase 4, derivada da decisão do operador de 2026-12-15
> (`ADDENDUM-browser-x-brand.md` §7.2): controle humano é **ator nativo do motor**, não uma
> transmissão externa. Contrato de produto/UX: [`HUMAN-CONTROL.md`](HUMAN-CONTROL.md); pesquisa,
> medições e ADRs: [`STREAM-RESEARCH.md`](STREAM-RESEARCH.md). Esta fase **não** renumera a fase 6
> e pode andar em paralelo às fases 1–5.

### 14.1 Estado real (2026-12-15)

| Peça | Status | Evidência |
|---|---|---|
| Crate `rowser-stream` (P0 + P1) | **Mergeado @ `3cc43c1`** | merge `659309c` (P1 `86833c0` sobre P0 `1abf27f`, base `c523906`); ~5.1k linhas src+tests; sem deploy |
| Estados/lease nativo | Feito | `HumanControl`/`SessionLease`; um lease por `(raptor,tab,origin)`; irmãos seguem; timer real de expiração |
| Token/capability | Feito | `rstr1` HMAC single-use, TTL 1–300 s, bind raptor/tab/origin/challenge, replay, revoke, rate-limit |
| WS v1 + frames/ack | Feito | binário `[len][header][JPEG]`, `seq`, ack window 8, hub latest-only, drop-not-block; `contract_json` |
| Input completo + pump | Feito | pointer/drag interpolado, wheel, teclado/texto, IME, touch/pinch, foco; pump coalescido com p95 ≤250 ms assertado (54–71 ms medidos) |
| `GatedTab` (pausa do agente) | Feito | escritas semânticas recusadas; leituras livres; `protocol_send` checa o lease e o dispatch recusa tools de página na pausa (p4-relay `8304a9c`); `GuardedTabDriver`/`check_lease` fecham raw CDP e `execute` aninhado (p4-core `00ddb3e`; `execute` real não linkado nos testes) |
| Desconexão/reconexão | Feito no crate | graça 5 s + resume rotativo; sem resume → `failed/human_disconnected` + revogação + notifier |
| Multi-operador | Feito no crate | 2ª `auth` → `busy` sem gastar token; `resume` substitui controlador; antiga recebe `substituted` |
| Pixel-crop server-side | Feito no crate (poll) | `register_tab_cropped` + `captureScreenshot{clip}`; piso ~46 ms, não é vídeo; E2E real do crop |
| Webhook/CLI | Feito no crate | `WebhookNotifier` (HMAC, só metadados); CLI `rowse-stream` `protocol`/`states` |
| SDK/UI/mobile/a11y | Não iniciado | P1 abaixo |
| Relay/MCP/integração | **Feito atrás da flag Rowser** | tool `human_control` em `browse-relay/src/human_control.rs` (módulo separado); default OFF preserva 35 tools/protocolo v3; sem deploy |

### 14.2 Backlog P1

Convenções de teste/esforço: as mesmas do §2. `H7-*` depende de `P4-04` (transporte atual) e da
integração do motor; nenhum item toca o relay vivo sem a flag e o gate.

> **Estado 2026-12-15 (final @ `3cc43c1`):** a parte de crate/relay de H7-01 (p95 ≤250 ms),
> H7-02 (crop medido), H7-03 (graça/reconexão), H7-04 (`busy`/resume), H7-05
> (webhook/CLI/`contract_json`) e H7-09 (`human_control` atrás da flag) está **mergeada**
> na integração (`659309c`/`3cc43c1`); o que resta é a camada de produto
> (UI/SDK/notificação completa/painel p/ `take_pending_token`), o gate
> `protocol_send` no dispatch do relay, B10, durabilidade, OOPIF, a11y e os gates
> humanos H7-15.
>
> **Atualização pós-`p4-relay` (2026-12-15, @ `8304a9c`/`716a331`):** o gate `protocol_send`
> no dispatch do relay, o B10 no stream, a unificação `request_flare`↔`HumanControl` e o reaper
> durável **foram fechados no relay** ([`FLARE-AUDIT-TUNNEL.md`](FLARE-AUDIT-TUNNEL.md) §8).
> **Pós-`p4-core` (`00ddb3e`):** o gate fechou no driver (`GuardedTabDriver::protocol_send`/
> `check_paused`) e no `check_lease` do `execute` aninhado; `take_over` em `Paused` expirado
> renova o token (supersede, OOB) e as trilhas de audit são reconciliadas (§8.8).
> **Seguem abertos:** `execute` real não linkado nos testes do relay, `foreground`/`bringToFront`,
> chave/replay em memória, journal single-host, WebRTC/QUIC (ADR-2), UI/SDK/mobile/a11y e H7-15.
> A fase 7 **não** é declarada fechada.

| ID | Tarefa | Escopo (arquivos prováveis) | Deps | Aceite verificável | Teste | E | Risco/gatilho |
|---|---|---|---|---|---|---|---|
| H7-01 | Fechar p95 de input | `rowser-stream/src/server.rs`, `coords.rs` | — | p95 input→paint ≤250 ms local com cliente grosseiro (alvo ≤150–250); coalescer moves enfileirados, dispatch sem `await` por ponto ou cadência adaptativa; típico ≤66 ms mantido | `T1 rowser-stream e2e_slider` + medição real | M | reordenar/dropar move muda trajetória do slider → teste de caminho mínimo |
| H7-02 | Pixel-crop + zoom regional | `rowser-stream/src/server.rs`, `coords.rs`, `browse-cdp` capture | H7-01 | `view=crop` default com clip no servidor; `view=full` explícito; zoom/fullscreen normalizado ao crop; medir pipelining do piso de ~46 ms | medidor + `T1 rowser-stream crop` | L | piso do compositor limita a ~15–20 fps → não prometer fluidez sem medida |
| H7-03 | Desconexão/reconexão explícita | `state.rs`, `server.rs` | H7-01 | humano cai → `verifying`/`expired` com `reason:"disconnected"` (sem lease órfão); resume com ticket rotativo retoma `seq`/credit; 1 reconexão por ticket | caos de rede + `T1 rowser-stream reconnect` | M | reconexão dupla rouba lease → ticket single-use + teste |
| H7-04 | Multi-operador / 2ª conexão | `state.rs`, `server.rs` | H7-03 | 2ª conexão não dirige sem arbitragem; substituição explícita (`4410`) ou recusa; auditoria de quem/quando | `T1 rowser-stream multi_operator` | M | operador legítimo bloqueado → política explícita + release |
| H7-05 | SDK/CLI/eventos/webhook | crate/SDK, `cli/`, relay | H7-03 | `browser.handoff.request/takeOver/release/on("handoff.state")`; CLI `rowser handoff …`; webhook HMAC `handoff.requested/resolved` só metadados | unit + fixture HTTP | L | contrato vira dívida → versionar `contract:1` e campos opcionais |
| H7-06 | Mobile/touch/pinch real + a11y | UI/console, `rowser-stream` touch | H7-02 | toque/pinça em device real; botão devolver sempre alcançável; foco/contraste/aria-live/teclado/reduced-motion | E2E mobile + checklist a11y | M | pixel canvas sem DOM paralelo → camada de status/controles |
| H7-07 | Gravação/replay opt-in | `browse-capture`, `rowser-stream` sink | H7-02 | off por padrão; opt-in reusa MJPEG→MKV/webm; retenção declarada; campo revelado nunca gravado | `T1 browse-capture recording` | M | gravar frame com senha revelada → B10 antes do start |
| H7-08 | WebRTC só com gatilho | `trait Transport`, crate nova | H7-01,H7-02 | só se p95 real >250 ms com WS, banda móvel > orçamento com corpus real ou requisito de vídeo contínuo; ICE/TURN/SDP testados | harness de rede/NAT | L | complexidade sem ganho medido → ADR-2 bloqueia |
| H7-09 | Integração relay/MCP atrás de flag | `browse-relay/src/rowse.rs`, `tools.rs` | H7-03,H7-05 | `human_control {request|take_over|release|status}` atrás de flag; `request_flare` compatível; `GatedTab` no caminho do agente; 35 tools default intactas | `T1 browse-relay human_control` | L | regressão da superfície → paridade byte-a-byte sem flag |
| H7-10 | Detector Arkose/FunCaptcha | `browse-page/src/challenge.rs` | — | vendor/kind reconhecidos; desconhecido → `generic`; sem falso positivo no corpus | fixture + `T1 browse-page challenge_arkose` | M | variação de widget → kind `interactive`/`block` explícito |
| H7-11 | OOPIF/captcha cross-origin | `browse-page`, `rowser-stream` input | H7-02 | captcha em iframe filho recebe input/crop corretos; limitação documentada se não cobrir | E2E iframe | M | frame sintético fora do AX/screenshot → sessão por frame |
| H7-12 | B10 no stream/gravação | `rowser-stream/server.rs`, relay gate | H7-07 | senha revelada recusa frame/gravação (mesmo B10 do relay); campo `type=password` mascarado por padrão; nenhum pixel "redigido" por conta | `T1 rowser-stream b10` | S | integrar sem furar o gate atual → reusar a checagem do relay |
| H7-13 | Token/lease/audit duráveis | `token.rs`, `state.rs`, OpenBao | H7-03 | chave via OpenBao/rotação; restart não reabilita token gasto; leases órfãos expiram; purge do replay cache | `T1 rowser-stream durability` | M | replay após restart → cache persistido ou TTL curto + fail-closed |
| H7-14 | Unificar `rowser-flare` + `HumanControl` | `rowser-flare/src/pause.rs`, `state.rs` | H7-04 | estados `PausedForHuman` ↔ lease (`paused/human_active`) sem dois atores; token único com bind de challenge | `T1 rowser-flare human_control_bridge` | M | duas fontes de verdade → um dono do estado por Raptor |
| H7-15 | E2E com captcha real (gated) | operador via `handoff` | H7-09 | hCaptcha/reCAPTCHA/Turnstile/Arkose resolvidos por humano real; drag/teclado/2FA; outcome + auditoria sem conteúdo | sessão gated | S | captcha de terceiro/ToS → só conta do operador, sem loop de retry |

### 14.3 Pronto da fase 7

1. p95 de input ≤250 ms em rede local com cliente grosseiro (alvo ≤150–250 ms) e sem regressão do
   caminho do agente.
2. Pixel-crop/zoom medido (não prometido) e `view=crop` como default de privacidade.
3. Desconexão/reconexão e multi-operador com estado explícito, sem lease órfão.
4. SDK/CLI/webhook/notificação e UI/mobile/a11y entregues com contrato `contract:1`.
5. Integração relay/MCP atrás de flag, 35 tools/protocolo v3 intactos sem a flag, `request_flare`
   compatível.
6. Zero token/texto/cookie/frame em log/audit/evento; B10 respeitado no stream/gravação.
7. E2E real com operador (captcha/2FA) e auditoria só de metadados.

## 15. Produto — conceito visual e intenção de produto (2026-12-15)

> **Norte de UX, não fase nova nem gate.** Contrato: [`PRODUCT-VISUAL.md`](PRODUCT-VISUAL.md);
> wireframes: [`assets/product-visual-wireframe.svg`](assets/product-visual-wireframe.svg) (mobile) e
> [`assets/product-visual-desktop-wireframe.svg`](assets/product-visual-desktop-wireframe.svg) (desktop/web, §8).

Conceito visual fornecido pelo operador (3 telas mobile, 2026-12-15) adotado para a superfície
humana do Rowser:

1. **Intent Launch** — a pessoa declara o resultado em linguagem natural (`→ Hunt`), com sugestões
   (chips) e Hunts recentes; topo `● Pack ready · N slots`. Intenção: time-to-intent mínimo; nada
   de browser/aba/CDP/JS na superfície humana.
2. **Parallel Swarm** — `HUNT #… · ACTIVE`, N Raptors, objetivo + progresso, cartões por Raptor
   com papel/etapa, status/fase, `Flank: <região>` e ref lógica `vault://…`; rodapé
   "N instances running in parallel". Intenção: transparência do swarm; handoff Flare no cartão do
   Raptor (pausa só aquele, irmãos seguem); B10 em qualquer frame/thumbnail.
3. **Automated Packs** — *Automations* com busca, filtros `All/Scheduled/Completed`, cartões de Pack
   (cadência/trigger, nº Raptors, `vault://ref`, toggle On/Off, `Run`/`View`) e FAB `+`. Intenção:
   reuso operacional (o que funcionou vira Pack agendado/por gatilho); superfície de custo/limites.

Navegação inferior fixa: **Hunt · Packs · Vault · Metrics**. Paleta oficial em [`BRAND.md`](BRAND.md)
(`#0F172A`, `#D9531E`, `#475569`, `#94A3B8`) sobre canvas claro `#F5F6F8`/cartões brancos; flat,
sem gradientes/mascotes extras; wordmark `rowser` minúsculo + `ephemeral.co`.

**Desktop/web ([`PRODUCT-VISUAL.md`](PRODUCT-VISUAL.md) §8, 2026-12-15, `ef6f160`):** shell de
browser conceito com 3 abas **Hunt (New Command)** / **Swarm Execution (`#HUNT-741`)** /
**Automated Packs (Workflows)** — a relação mobile×desktop é Intent Launch→Parallel Swarm→
Automated Packs; bottom nav mobile (Hunt/Packs/Vault/Metrics) vira abas, e **Vault/Metrics
ausentes no desktop são gap/decisão**. Correções honestas C9–C15 registradas em §8.4/§8.5:
`//content` é falso hoje (Fases 0–5 são Chromium headless CDP processo-por-Raptor; `//content`
só Fase 6 — P6-03 registrado em 2026-12-15 como diretiva para executar a fase, mas
`//content` **não construído** e §12-6 não fechado, ver [`P6-ENGINE.md`](P6-ENGINE.md));
`PACK #HUNT-741` mistura taxonomia (ler `HUNT #741`); `0 Flares` e
`65%`/`0m42s` não têm métrica/agregação hoje; `64 idle slots` é ilustrativo (sem telemetria de
slots); `my.ephemeral.co` é conceito (domínio/auth/tenancy = decisão do operador); Flank IDs são
label região+slot e `vault://` é só ref (B10 nunca na tela). Wireframe desktop:
[`assets/product-visual-desktop-wireframe.svg`](assets/product-visual-desktop-wireframe.svg).

**Estado honesto:** a UI mobile/web/console **não existe** ainda; o conceito mapeia para
primitivas reais existentes/parciais (Hunt/Pack/Raptor/Flank/percepção AX/Imprint/Vault/Flare/audit
metadata-only — tabela em `PRODUCT-VISUAL.md` §4) e para lacunas explícitas (planner de intenção→
Hunt, agregação de progresso, Packs agendados/trigger, UI de Vault/Metrics, auth/tenancy em
`cloud.ephemeral.co`). Construção futura deve respeitar: intenção nunca vira JS/CSS arbitrário;
segredo só como `vault://` (nunca na tela); B10; Flare token out-of-band; audit/Metrics metadata-only;
a11y; 35 tools default/flag OFF intactas (P6-03 registrado, §12-6 não fechado — ver
[`P6-ENGINE.md`](P6-ENGINE.md)). Decisões de plataforma/auth/i18n/planos ficam
com o operador.
