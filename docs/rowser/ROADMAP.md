# Rowser — Roadmap executável (fases 0–6)

> Derivado de: `ARCHITECTURE.md`, `MCP.md`, `SECURITY.md`, `TOOLS.md`, handoff
> `rowser-20261215` (contrato/decisões), `phase1-subagent-report.md`, `rust-research-report.md`,
> `SPEC-GEMINI.md`. Nada aqui foi inventado: cada tarefa tem origem num doc ou numa evidência medida.
> PT-BR; identificadores, paths e código em inglês. Sem segredo/PII. Sem commit.

## Status por fase

| Fase | Entrega | Status real | Evidência |
|---|---|---|---|
| 0 | CLI/pacote `rowser`, alias, marca/docs, updater isolado, contrato das 9 tools | **Feita** | Superfície default intacta: 35 tools MCP com Labs off / 36 registradas |
| 1 | Raptor isolado + Flank | **Protótipo provado + integração parcial (Fase 1 em andamento)** | Protótipo: `Target.createBrowserContext` isolou cookies/storage e resolveu 407 via `Fetch` em teste (Chrome 159). Integrado: **processo Chromium por Raptor** (`launch_raptor` tipado), sem pool multi-contexto (P1-11 mediu `Not allowed` pela extensão). Crates `rowser-raptor`/`rowser-pack` entregues (ator/Hunt fake), tool `hunt` pendente (P1-09). Flank hardening (5 testes) + geo por Raptor em Chrome real; soak curto 3 s flat, 1 h manual não rodado |
| 2 | Imprint cifrado + clone | **Protótipo provado + integração parcial** | Envelope ChaCha20-Poly1305/AAD/sha256 com canário ausente provado; integrado **em memória** (cookies + local/sessionStorage), **sem IndexedDB**, sem persistência em disco |
| 3 | Percepção AX | **Protótipo provado + integrada (em andamento)** | Fixture: 290 nós → 30 (−90% vs HTML cru na projeção). Integrado: `ax_snapshot` `compact`/`aria`/`ax` sem emitir `value` (nem descendentes textuais de valor) e `act` por `ref`/`backendNodeId` com recheck anti-TOCTOU; OOPIF fora da sessão principal; E2Es reais cobrem canário e ação (P3-07) |
| 4 | Flare HITL por Raptor | **Protótipo provado + integração parcial** | Crate `rowser-flare`: token single-use + teste 3 Raptors (irmãos seguem). Integrado: `request_flare` via `handoff` atual + token interno; ator/WebRTC/QUIC **não wired** |
| 5 | Vault + TOTP | **Protótipo provado + integração parcial** | `rowser-vault`: vetores RFC 6238 validados, `SecretValue` zeroizado. Integrado: `vault_fill` delega a `fill_secret` e `vault_totp` preenche código TOTP (6/30/SHA-1) atrás da flag; sem OTP IMAP/webhook |
| 6 | Engine `//content` | **Não iniciada** | Gatilhos de [`ARCHITECTURE.md`](ARCHITECTURE.md) inalterados (exigência de produção impossível via CDP + impacto medido + equipe C++ aprovada) |

> **Integração atual (2026-12-15):** branch `rowser-integration` @ `82efabb` (base destes docs).
> E2E real `rowse_e2e` executado e verde (6 runs; 1 falha sob carga quando o watchdog matou o
> Chrome de teste no trigger RSS antigo), Flank hardening com 5 testes Chrome real e
> `vault_totp` atrás da flag. Detalhes e limites em [`INTEGRATION.md`](INTEGRATION.md). A §1
> abaixo é o retrato dos protótipos e não é reescrita.

> **Atualização datada 2026-12-15 (Fase 1 medida @ `82efabb`):** fecha-se o **P0-R3**
> (`8c63bdb`) e avançam **P1-06/07/08/10/11/12/13** e **P3-07** (tabela abaixo, com
> SHA/evidência). **Seguem em andamento, sem afirmação de fechamento:** P0-R4 (edition 2024/lints),
> P1-09 (tool `hunt`), toda a Fase 2, a Fase 5 além do já integrado atrás de flag e o stream/
> HumanControl nativo. O backlog §3–§9 e o §1 são preservados como histórico; o estado corrente
> das tarefas é esta nota + a tabela seguinte.

## Status das tarefas (medido @ `82efabb`, 2026-12-15)

| ID | Status | SHA | Evidência / limite honesto |
|---|---|---|---|
| P0-R3 | **Fechado** | `8c63bdb` | `browse-script` recusa `eval`/`page.evaluate`/`locator.evaluate`/`query` (`$$eval`/`evaluateAll`) em aba com registry de segredo (mesmo erro do `eval`, sem valor, antes do attach); teste `browse-script --test execute_secret_guard` |
| P1-06 | Feito (crate) | `571385d` | `rowser-raptor`: ator/estados/cancel token pai→filho/sem `Mutex`; 5 unit + 16 integração. Sem adaptador de driver real (fica P1-07/P1-08) |
| P1-07 | Feito (crate) | `1cce7ff` | `rowser-pack`: `PackLimits`, scheduler, Hunt validate/barrier/`CollectAll`/`FailFast`/timeout/drain; 15 unit + 12 integração; p95 barrier 8 ~0,9–1,2 ms <50 ms (fake, sem Chrome) |
| P1-08 | Feito atrás de flag | `38f9559` | `launch_raptor` erro tipado `isolated_context_not_available`, sem fallback p/ perfil do usuário, cleanup/perfil `0700`, endpoint loopback; `spawn_raptor`/`destroy_raptor` com 2 Raptors reais; flag OFF 6 / ON 13+1 (relay) |
| P1-09 | **Pendente** | — | Tool MCP `hunt` não registrada; o scheduler existe na crate `rowser-pack` |
| P1-10 | Feito atrás de flag | `38f9559` | Flank `geolocation` por Raptor + TZ/locale/UA/viewport/geo testados (`raptor_flank`, `spawn_raptor`, `rowse_e2e`); `grantPermissions` é browser-level no processo dedicado; OOPIF/worker fora |
| P1-11 | Feito (decisão medida) | `a145376` | [`CDP-LIMITS.md`](CDP-LIMITS.md): relay/extensão Chrome 159 recusa `Target.createBrowserContext`/browser-level `Not allowed`, TZ/locale só trusted clients; mantém processo-por-Raptor |
| P1-12 | Feito parcial honesto | `84c6133` | Soak curto default 3 s flat (RSS 5520→5544 kB, fds 10→10, threads 6→6, zumbis 0, permits 0); `SOAK_FULL=1` 1 h manual **não rodado**; failpoints/supervisor `driver_lost`→Failed→novo Raptor (`CollectAll`), `FailFast` sem reposição; 100 targets create/dispose `getTargets` 3→3, fds 13→13; kill Chrome real → falha sem zumbi + relaunch. Kill e supervisor provados em metades separadas; 100 targets ≠ `createBrowserContext` |
| P1-13 | Feito (crate) | `1cce7ff` | Telemetria metadata-only: ids Swarm/outcome/duração, sem texto livre/segredo (canário ausente provado) |
| P3-07 | Feito atrás de flag | `0704832` (+`48805e8`) | Tool `act` por `ref`/`backendNodeId` com recheck `DOM.describeNode`; sem CSS de nome/id, sem `secret_ref`/JS, texto não ecoado; lease gate inclui `act`/`vault_fill`/`vault_totp`; `rowse_tools` 18, `rowse_act_e2e` 1. Limites: frame principal, refs `aria` fora, sem hit-test/upload/drag/dialog |
| P0-R4, P2-*, P5-* (além do integrado), stream | Em andamento | — | Não fechados; não afirmar conclusão sem evidência nova (ver `PHASE-HANDOFF.md`) |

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

## 9. Fase 6 — Engine (só com gatilho)

| ID | Tarefa | Escopo | Deps | Aceite verificável | Teste | E | Risco/gatilho |
|---|---|---|---|---|---|---|---|
| P6-01 | Medir tells CDP/headless | `tests/detection_matrix.rs`, doc | fases 1–5 em produção | % de sessões bloqueadas por tell CDP/headless; Raptors/host atingível no orçamento | execução medida + relatório | M | número sem corpus → amostra ≥200 sessões |
| P6-02 | Spike CEF vs `//content` | doc `docs/rowser/ENGINE-EVAL.md` | P6-01 | custo (build, CI, FTE, binário, licença) dos dois caminhos | revisão doc | M | CEF resolve 80% → não construir Chromium |
| P6-03 | Go/no-go do operador | doc + handoff | P6-02 | 3 gatilhos do `ARCHITECTURE.md` §4 todos satisfeitos e assinados | decisão registrada | S | **sem decisão, fase 6 não começa** |
| P6-04 | Scaffold `//rowser` + `cxx::bridge` mínimo | `BUILD.gn`, `core/`, `rust/rowser-ffi` | P6-03 | hello-world bidirecional compila; `unsafe` só no `rowser-ffi` com safety comment | build GN + gtest | L | checkout ≥100 GB, build 45–120 min |
| P6-05 | `ContentEngine` atrás de `trait Engine` | `browser/`, `core/`, `rowser-pack` | P6-04 | paridade de comportamento com `CdpEngine` nos testes de conformidade | suíte de conformidade | L | acoplar fases 1–5 ao cxx → proibido |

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
| Fase 6 por entusiasmo | PR de C++ sem P6-03 | bloquear: decisão do operador é pré-requisito |
