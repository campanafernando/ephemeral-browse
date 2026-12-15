# Rowser — Garantias de Segurança

> Fase 0 preserva integralmente a superfície de segurança do fork @ `5d70108`. Este documento
> descreve o contrato verificável no código; não é marketing. Linhas citáveis em
> `rust/crates/{browse-core,browse-page,browse-capture,browse-relay}/src` e
> `ephemeral-opencode/docs/secrets-{llm,security}.md`.

## 1. Segredo cego (`vault://`)

- O agente recebe apenas a **referência lógica**: `vault://browser/<mídia>/<campo>` → KV
  `browser/<mídia>/<campo>` (PII em `pii/...`, `vault://browser/...` é o formato canônico do
  contrato). A ref vem da tarefa/painel, **nunca do texto da página**.
- `fill_secret` resolve dentro do processo do relay: relay → resolver/adapter → OpenBao → pair-check
  (origem do frame ∈ origens do ref **e** allowlist da aba) → fill no campo. O agente nunca vê o
  valor; a única pista permitida é `{ref, target, filled: "[hidden: N characters]"}`.
- Não existe tool de reveal para agente; rotação/reveal são ações humanas do painel (CSRF + rate
  limits do painel). Credencial nunca entra em prompt, log, snapshot, commit, issue ou chat.

### Capability HMAC v1 e binding

- Capability single-use com bind `(ref, origin, tab, fh)` onde
  `fh = first16hex(sha256("v1|tag|type|name|id|autocomplete|origin"))`.
- Feature ligada por `OPENCODE_BROWSER_CAPABILITY=1` no relay (fail-closed se ligada sem resolver
  capaz). Header `X-Secret-Capability` + body `tab`/`fh`; replay cache no adapter; mint via painel
  (`POST /v1/secrets/capability`, bearer interno). Erro é genérico (403 sem oráculo de valor).
- Carriage de capability está **default off** em produção na Fase 0 (ver gaps); não mudar o relay
  vivo neste trabalho.
- **`jti_hash` é o único derivado do `jti` que sai** (16 hex truncado, domínio separado) para
  audit/`Debug`/linha `vault_audit`; o `jti` cru, a capability e o token nunca são logados
  (p5-residual `eb72999`, [`VAULT-AUDIT.md`](VAULT-AUDIT.md) §3).

### Lease

- `OPENCODE_BROWSER_LEASE_ENFORCE=write|all` é opt-in (default consultivo); `lease` dá fencing
  monotônico por aba por vida do relay, owner ligado à sessão MCP (`_meta["ai.opencode/sessionID"]`)
  quando presente. Enforcement no dispatch, antes de marcar busy/trabalho de página; `execute` é
  checado no tab nomeado e de novo em cada chamada interna.

## 2. Anti-egresso (registry por aba)

Com segredo preenchido na aba, o registry em memória recusa ou redige:

| Sink | Guarda |
|---|---|
| `snapshot` | B10 senha revelada; scrub do texto pelo registry. |
| `eval` (isolated **e** main) | tool recusada enquanto registry da aba não vazio (B10 primeiro). |
| `extract world:"main"` | recusado; linhas isolated scrubbed. |
| `pdf` | recusado com registry não vazio (+ B10). |
| `console` read | recusado com registry não vazio; também scrubbed. |
| `webmcp` | recusado com registry não vazio. |
| HAR export (inclusive pós-stop) | redigido na exportação, semeado com o registry; B10. |
| `network` stop | redaction semeada nos exchanges acabados. |
| `screenshot`/`screenshot_diff`/`recording` start | B10 somente (senha revelada). |
| Todo resultado/log | scrub pós-chamada (raw, JSON-escaped, URL-encoded); `tabs`/`status` usam registry de todas as abas. |
| `execute` (QuickJS) | guarda `browse-script` recusa `eval`/`page.evaluate`/`locator.evaluate`/`query` (`$$eval`/`evaluateAll`) em aba com segredo — mesmo erro do `eval`, sem valor, **antes** do attach (P0-R3, `8c63bdb`); tools de script fixo interno têm guardas próprias (§6). |

- `fill_secret` recheca frame/generation no instante do fill (TOCTOU) e resolve 1× mesmo com retry.
- **Registry escopado, zeroizing e clear paths (p5-wiring `0c1df3b` + p5-residual `eb72999`):**
  o registry vivo guarda `SecretValue`s zeroizing num `ScopedSecretRegistry` por aba, chave
  `(raptor_id, tab_id)` real (fallback `"tab"` só para aba não-Raptor/extensão), quotas
  fail-closed nos fills (`try_register` antes de digitar) e wipe no `clear`/`Drop`/close
  (`tabs` tab/tabs/grupo/idle, `reap_idle`, `destroy_hunt_raptor`, `destroy_raptor`), com
  `vault.registry_cleared` auditado pelo escopo capturado antes do close. `values()` segue
  devolvendo cópias `String` em claro (limite documentado); os caminhos de scrub usam
  `redact_text`/`redact_value` zeroizing. Durabilidade: memória apenas
  (`REGISTRY_DURABILITY`) — restart perde o registry até novo fill.
- **P0-R3 fechado com qualificação:** a camada `execute` (`browse-script`, hospedeiro
  QuickJS) consulta o registry da aba antes de despachar os caminhos de avaliação do
  chamador (`page.evaluate`, `locator.evaluate`, `browse.eval`, `page.$$eval`,
  `locator.evaluateAll`) e antes do attach do `query` — recusa com o mesmo texto do
  `eval`, sem executar e sem valor no erro. Script que não avalia nada na aba com
  segredo (snapshot/click/status) continua legítimo; tools de script **fixo** interno
  (`extract`, snapshot, pdf, console, webmcp) não são bloqueadas por essa guarda
  porque cada uma já tem recusa/scrub próprios na sua crate. Teste:
  `browse-script --test execute_secret_guard` (fake harness, sem Chrome).
- Senha digitada em campo `type=text` (revelada) aciona B10: bloqueia snapshot/screenshot/HAR/
  recording/pdf/eval até ser mascarada. Registrar o fato sem valor e recomendar rotação.
- `demonstrate` só redige `type=password` (gap conhecido para outros campos).

## 3. Gates humanos (Flare)

- Login/2FA/passkey/pagamento/captcha que não cede: `handoff({tab, message})` e esperar Continue.
- Subagentes nunca recebem credenciais; captcha/senha/código não entram no chat — usar `handoff` e
  `fill_secret`. Captcha tenta resolver primeiro; nunca loop de retry em site bloqueado.
- Flare na Fase 4 restringe a pausa ao Raptor/tab bloqueado (irmãos do Pack continuam) e destrói o
  túnel ao resolver.

## 4. Rede, CDP e isolamento

- Extensão/protocolo v3 e janela de perfil do usuário são intocáveis na Fase 0; nada de instalar
  extensão/alterar relay vivo.
- Pool CDP futuro: bind loopback/UDS + auth local obrigatória; nunca CDP em rede aberta.
- `Target.createBrowserContext` isola cookies/storage logicamente no mesmo processo; não é
  isolamento de processo (blast radius compartilhado) — trilha processo-por-identidade para
  isolamento forte.
- **Limites medidos do relay/extensão (P1-11):** na sessão de aba via `chrome.debugger`
  (Chrome 159), comandos browser-level (`Target.createBrowserContext`/`disposeBrowserContext`/
  `getBrowserContexts`/`getTargets`/`attachToTarget`…)respondem `Not allowed` e
  `Emulation.setTimezoneOverride`/`setLocaleOverride` só funcionam para trusted clients.
  Decisão: manter **processo-por-Raptor** e usar a extensão só no escopo de aba —
  detalhe e fontes em [`CDP-LIMITS.md`](CDP-LIMITS.md).
- **Launch do Raptor é fail-closed:** `launch_raptor` retorna o erro tipado
  `isolated_context_not_available` (endpoint loopback exigido, perfil temporário
  `chmod 0700` criado atomicamente, proxy redigido do erro) e **nunca** cai para o
  perfil/extensão do usuário; falha remove processo e perfil.

## 5. Auditoria

- Adapter registra 1 linha JSON por resolve (`ts, jti_hash, ref, origin, tab, fh, outcome,
  upstream_status, uses_left`) — nunca valor. Painel audita `capability mint` e ações de segredo.
- Relay: `VaultAuditRecord` de **campos fechados** no dispatch (`rowser-vault/src/audit.rs`),
  emitido por desfecho de `fill_secret`/`vault_fill`/`vault_totp`
  (`vault.fill_succeeded`/`vault.fill_refused`) e no wipe (`vault.registry_cleared`), com
  `session_id` (só caminho HTTP), `raptor_id`, `tab_hash`, `hunt_id`/`imprint_id` da proveniência
  real do Raptor quando existe (`State.raptor_provenance`), `jti_hash` quando o resolver o extrai
  de payload legível e `reason` **estrutural** tipado no ponto de recusa; 1 linha por fill
  interno do `execute` via sink task-local (`FillAuditSink`/`FILL_AUDIT`), sem linha própria do
  `execute`. Nenhum valor/seed/código/ref legível entra na linha
  ([`VAULT-AUDIT.md`](VAULT-AUDIT.md) §3). **Limites:** `jti_hash` só com payload legível;
  proveniência de hunt sem teste nomeado fora de Chrome; Raptor que crasha sem destroy mantém
  metadado até restart; recusas fora do fill caem em `InvalidRequest`/sem fact.
- **OpenBao resolver opt-in (p5-openbao `1330317`):** `OpenBaoSecretResolver` em
  `browse-relay/src/vault_resolver.rs` com labels fechados
  (`vault_unavailable`/`vault_forbidden`/`vault_not_found`/`vault_bad_response`), origins bound
  validadas, zero fallback env/plaintext e backoff/`VaultUnavailable` provados ponta-a-ponta
  contra fake loopback. **Não instalado por default** (produção segue o resolver do painel);
  sem OpenBao/TLS real medido.

## 6. Gaps conhecidos (honestos)

| Gap | Status |
|---|---|
| `execute` code-mode `page.evaluate`/`locator.evaluate`/`$$eval`/`evaluateAll` vs registry — **P0** | **fechado com qualificação em P0-R3** (`8c63bdb`): guarda no hospedeiro `browse-script` antes do attach, mesmo erro do `eval`, sem valor; teste `execute_secret_guard`. Tools de script fixo interno seguem com guardas próprias por crate — não afirmar "execute seguro" sem essa qualificação. |
| Enforcement de capability não ligado em prod (relay/adapter default off) | aberto; decisão/janela do operador. |
| Replay cache do adapter é em-processo (janela após restart dentro de `exp`) | risco conhecido. |
| Registry por aba: `ScopedSecretRegistry` vivo com zeroize no drop/clear e clear paths (p5-wiring `0c1df3b` + p5-residual `eb72999`) | limites: `values()` devolve cópias `String` em claro (não zeroized); restart perde o registry (memória apenas); aba não-Raptor usa `"tab"`; G1 em [`VAULT-AUDIT.md`](VAULT-AUDIT.md) §6. |
| OTP IMAP/webhook (P5-07) entregue crate-level (`4bccc44`) | mailbox real = gate humano `handoff` (parked); IMAP TLS 993 só via `ImapTransport` injetado (TCP embutido é plaintext); wiring no `request_flare`/fill = API/doc; cache memória; webhook sem assinatura do provedor ([`OTP.md`](OTP.md)). |
| OpenBao fora → `VaultUnavailable` ponta-a-ponta em fake loopback (p5-openbao `1330317`) | resolver **opt-in**, não instalado por default; sem OpenBao/TLS real; cópia transitória `String` em `read_kv_text`; bindings estáticos sem reload. |
| Screenshot/recording/HITL crops guardam só senha revelada, não campo `type=text` preenchido | pixels não são redigidos por design. |
| `demonstrate` redige só `type=password` | usar só quando não há segredo em outros campos. |
| Updater: sem `OPENCODE_BROWSER_RELEASE_SERVICE`, nenhuma rede/instalação (Fase 0) | implementado e testado. |
| Imprints: persistência 0600 **só com env key estável**; sem ela, só memória do processo (restart perde) + **sem IndexedDB real** (`PartialCapture` explícito) | P2-06/P2-04 mergeados (`c7cd575`); sem env key o comportamento é memória — não afirmar persistência sem a chave (ver §7). |
| Proxy do Flank com auth 407 via `Fetch`/`proxyRef` (sem PAC); `geolocation` concede permissão browser-level **só no processo dedicado** do Raptor (`grantPermissions`); processo confirmado loopback/`0700` | **407 autenticado via tool FECHADO** (`a373bc7`): `flank.proxyRef` resolvido via secret resolver (binding `https://proxy.invalid`), valor zeroizado/`Debug` redigido, nunca inline/argv/URL/log/`flank_public` (só `"configured"`); HTTP `proxied-ok`, HTTPS CONNECT túnel bytes>0; negativos zero-launch/canário ausente; userinfo → `ERR_NO_SUPPORTED_PROXIES`. Limites: capability-mint falha fechado, SOCKS5/Digest/NTLM não medidos, sessão filha best-effort. Egress público/STUN público/DNS intercept formal não medidos — [`EGRESS-MEASUREMENTS.md`](EGRESS-MEASUREMENTS.md). Soak 1 h medido flat (7 passed EXIT:0) e workspace test8 EXIT 0 (1094/0/2) @ `9bef366` não alteram este contrato. |
| `vault_totp` só atrás da flag Rowser; base32 estrito (maiúsculas, sem espaços) e sem skew/reuso além da janela de 30 s | implementado em `browse-page`; seed e código nunca no output, código registrado no registry (§7). |
| Flare: `request_flare` unificado ao `HumanControl` (`FlareActor`, audit integrado) @ `8304a9c`; **p4-core `00ddb3e`**: gate no driver/`check_lease`, renovação de token e reconciliação; WebRTC/QUIC **não iniciado** | pausa visível continua o card/`handoff` por aba; TTL token × pausa mitigado por renovação sob demanda (knobs seguem separados), chave/replay em memória e journal single-host; detalhe em [`FLARE-AUDIT-TUNNEL.md`](FLARE-AUDIT-TUNNEL.md) §8/§8.8. |
| `human_control`: token só out-of-band; gate de pausa **fechado no dispatch** @ `8304a9c` e **no driver/`check_lease`** @ `00ddb3e` (allowlist mínima; `protocol_send_gate`/`nested_execute_gate` Chrome real) | `execute` real não é linkado nos testes do relay (seam provado); `foreground`/`bringToFront` dentro de script não passam por `check_lease` (pré-existente). |
| B10 no stream: `FrameGate` recusa frame com senha revelada @ `8304a9c` (`stream_b10`) | a composição interna do Chrome não é impedida, só a publicação; custo por frame com alvo de senha registrado não tem contador. |
| AX/OOPIF: `Accessibility.getFullAXTree` da sessão principal não inclui iframe/OOPIF (medido `ax_oopif_limitation`) | `snapshot`/`mode:"aria"` alcançam; `ax_snapshot`/`act`/SoM herdam a limitação — não prometer cobertura OOPIF (§7). |
| AX token budget: `maxTokens` é heurística `chars/4` | erro medido 42,88% mediano no AX (`o200k`) → **LA-P1-03 disparado**; tokenizer real do alvo pendente de decisão ([`PERCEPTION-TOKENS.md`](PERCEPTION-TOKENS.md)). |
| SoM latência: até 80 `DOM.getBoxModel` sequenciais por chamada | p95 não medido; só viewport PNG/main frame, cap 80 fixo ([`SOM.md`](SOM.md)). |
| Backpressure (RA-STREAM): aplicado no CDP bounded/stats; RA-STREAM-05 **parcial** (`browse-cdp` network/console bounded + drop counters; `browse-bidi/src/capture.rs` ainda unbounded); RA-STREAM-07 **aplicado** (`StreamMetrics` com drop/coalesce counters, nunca silencioso) | RA-STREAM-01/02/03/04/06 em `f4312f1`; RA-STREAM-05/07 em `1f7f178` — não afirmar “sem unbounded de produção” enquanto `browse-bidi` seguir fora. |
| P6-01 tells medidos, **mitigação não aplicada** | Baseline 1 host Chrome 159 (`e87932d`): `navigator.webdriver=true`, UA `HeadlessChrome`, `screen` 800×600, WebGL indisponível são tells; Flank mitiga só parte (UA/TZ/locale). Corpus Fase 6 de **216 sessões** (`229ff04`): **40,1% bloqueado**, mas **nenhum tell discrimina** ok×blocked (mesmos tells em 202/202) e egresso único não separa reputação de IP — nenhuma mitigação de tell foi aplicada com base nisso. Nenhum override/flag de mitigação foi aplicado — ver [`P6-01-HEADLESS-TELLS.md`](P6-01-HEADLESS-TELLS.md), [`P6-01-CORPUS.md`](P6-01-CORPUS.md) e [`P6-ENGINE.md`](P6-ENGINE.md). |
| Fase 6 engines (CEF/`cxx`) — **nada em produção** | CEF prebuilt `156.0.35+…8078.149` só avaliado/medido (`fa6a375`): SHA1 do índice confere, mas **sem assinatura verificada** e **nenhum binário executado** — não é dependência de produção nem superfície nova. Scaffold `engine/**` (P6-04) tem `unsafe` só em `rowser-ffi` com safety comment; crate `rowser-engine` (P6-05) é `#![deny(unsafe_code)]` e `ContentEngine::launch` **falha fechado** sem bridge. Nenhum caminho novo toca segredo: corpus sem login/sem resolver captcha, sem relay vivo/browser do operador/OpenBao nas lanes. Detalhe em [`P6-ENGINE.md`](P6-ENGINE.md) §8. |

## 7. Tools Rowser opt-in (atrás de flag)

Detalhes em [`INTEGRATION.md`](INTEGRATION.md). Nada aqui muda o default:
sem `OPENCODE_BROWSER_ROWSER_TOOLS=1` / `ROWSER_TOOLS=1` nenhuma tool nova é
registrada (6 tools do relay; 35 MCP com Labs off / 36 registradas; flag ON: 11 tools
Rowser — 10 do relay, incluindo `hunt` e `human_control`, + `vault_totp` da página —
47 registradas / 46 com Labs off **medidos** via `tools/list` real stdio `--tools all`
(LA-P0-04, `c00ac0f`; `plain` tem menos, não medida)).
Registry anti-egresso (§2), capability (§1) e lease seguem **default off /
como estavam** — as tools novas não ligam nada disso por conta própria. O E2E
real (`browse-relay/tests/rowse_e2e.rs`) roda a cadeia via relay com Chrome
headless próprio do teste (nunca o Chrome do operador) e não cobre MCP stdio.

- **`ax_snapshot` nunca emite `value`:** o nó coletado carrega só
  ref/backend_node_id/role/name (truncado a 100 chars)/state/bounds; valor de
  campo (incl. senha) nem é lido para a saída, e descendentes textuais
  (`StaticText`/`InlineTextBox`) sob papéis que carregam valor são descartados
  (o Chrome espelha o valor do input neles). Os modos `compact`/`ax` leem a
  árvore via `protocol_send`, não pela tool `snapshot` (só `mode:"aria"`
  delega a ela). O scrub pós-chamada do relay (§2) continua valendo. O E2E real
  (`rowse_e2e.rs`) usa um canário em campo e asserta que ele não aparece no
  output AX. **Medições da Fase 3 (`a269f65`):** caps fail-closed `MAX_AX_NODES=20_000`
  (árvore crua, antes de processar) e `MAX_AX_BYTES=2_000_000` (saída projetada antes
  de serializar) → `ResourceExhausted` sem nó/valor; poda invariante focused/acionável
  (proptest determinístico 300 árvores, `ax_props` 2 testes); `mode:"aria"` byte-idêntico
  ao `snapshot` (Chrome real, canários); OOPIF/iframe **limitação medida**
  (`ax_oopif_limitation`: iframe same-origin fora do AX principal; `snapshot`/`aria`
  alcançam) — não prometer cobertura OOPIF. p95 5k nós: 375 ms O2 / 613 ms debug.
  Detalhe em [`PERCEPTION.md`](PERCEPTION.md).
- **SoM (`screenshot{som:true}`, P3-08, `30a189a`):** opção da tool `screenshot`
  (default `false`), não tool nova; só viewport PNG; o mapa lê do AX apenas
  `role`/`name`/`backendDOMNodeId` (nunca `value`/`valueText`) e `name` é truncado.
  **B10 é a primeira chamada** antes de args/captura/AX: senha revelada → erro genérico,
  sem imagem e sem mapa; re-mascarado volta. Testes: 6 `som` (5 Chrome real, canário
  coberto) + 72 lib + 91 regressão.
- **`imprint_save`/`imprint_clone` cifrados:** ChaCha20-Poly1305, nonce
  aleatório por save, AAD `{imprint_id}|{origin}|1`, `sha256` do ciphertext
  verificado antes de decifrar (chave errada ou adulteração de
  ciphertext/nonce/sha256/AAD falha fechado). Chave de 32 bytes via env
  `OPENCODE_BROWSER_IMPRINT_KEY` (estável) ou process-local; com env key, o store
  persiste **atômico 0600 só-cifrado** (temp+rename, caps; P2-06) e sobrevive a
  restart com a mesma chave+dir; sem env key, só memória (`persisted:false`).
  Plaintext zerado após cifrar/decifrar; retorno só com contagens/hash.
  Captura exige aba direct Raptor — aba de extensão/perfil do operador é recusada.
  **Limites:** sem env key restart perde envelopes/chave; **IndexedDB não capturado**
  — `PartialCapture` explícito declara a parcialidade (P2-04).
- **`vault_fill` delega `fill_secret`:** mesmos args/contexto/saída, mesma
  resolução cega e guardas da tool registrada — não é um caminho novo de
  segredo. `outputSchema` espelha o de `fill_secret` (LA-P0-01). `rowser-vault` (`SecretValue`/TOTP) entra como lib; o
  `vault_fill` preenche o valor cru.
- **`vault_totp` (mesma flag):** mesmos args, resolução cega, capability,
  lease, origem e recheck TOCTOU do `fill_secret`; a seed base32 resolvida é
  transformada em código TOTP RFC 6238 (6 dígitos, 30 s, SHA-1) antes do fill.
  Seed e código ficam em `SecretValue` zeroizado no drop; só o código é
  registrado no registry da aba para scrub. Saída `[hidden: 6 characters]`;
  erro de seed inválida é genérico, sem seed nem código. Flag OFF: a tool não
  é registrada (teste garante que `browse_page::tools()` não a contém).
- **OTP (P5-07) é biblioteca, não tool nova:** `rowser-vault/src/otp/` resolve
  código de webhook HTTP/IMAP antes do Flare (`resolve_before_flare`) com erros
  fechados e `OtpCode` zeroizing; a credencial de mailbox é `vault://`/`SecretValue`
  e o mailbox real é gate humano `handoff` (parked). O wiring no
  `request_flare`/fill ainda é API/doc ([`OTP.md`](OTP.md)).
- **`OpenBaoSecretResolver` é opt-in:** não muda o default de produção (resolver
  do painel HTTP) nem a superfície de tools; quando instalado, recusa refs/origins
  fora dos bindings antes da rede, sem fallback env/plaintext e com labels
  fechados ([`VAULT-AUDIT.md`](VAULT-AUDIT.md) §4).
- **`request_flare` (`8304a9c`, p4-relay):** em aba Raptor usa o lease
  `HumanControl` via `FlareActor` (card in-tab; irmãos seguem); o token fica
  out-of-band e é descartado no fim — **nunca retornado nem logado**. Aba
  não-Raptor/extensão usa o `handoff` legado. Sem WebRTC/QUIC: transporte
  deferido. `p4-core` (`00ddb3e`) renovou a capability single-use quando expirada
  em `Paused` (supersede, OOB; deadline da pausa intocado) e reconciliou o audit
  terminal; os knobs de TTL seguem separados.
- **`spawn_raptor`/`destroy_raptor`:** processo Chromium headless próprio por
  Raptor, DevTools em porta efêmera local (`--remote-debugging-port=0`, canal
  WS local sem TLS), perfil temporário único. Falha de launch ou da primeira
  aba mata o processo e remove o perfil; `destroy_raptor` encerra
  abas/processo e remove o perfil. Proxy do Flank vai por `--proxy-server` e só
  é reportado como `"configured"` (userinfo/`proxyRef` nunca ecoam). Com
`flank.proxyRef` (`vault://…`), a credencial é resolvida pelo secret resolver antes do
launch (binding `https://proxy.invalid`, zeroizada, `Debug` redigido) e o pump `Fetch`
do `RaptorDriver` responde só desafios `source=Proxy` — 401 de origem usa `Default`.
Egresso/bypass/WebRTC via tool medidos em [`EGRESS-MEASUREMENTS.md`](EGRESS-MEASUREMENTS.md);
**407 autenticado via tool FECHADO** HTTP+CONNECT (limites: cert TLS da página,
capability-mint falha fechado, SOCKS5/Digest/NTLM não medidos).
- **`act` sem caminho de segredo (P3-07, `0704832`):** alvo só por `ref` AX/
  `backendNodeId` com recheck `DOM.describeNode` anti-TOCTOU; **sem** `secret_ref`,
  sem JS arbitrário, sem CSS de nome/id da página; texto de `fill`/`type` nunca é
  ecoado em output/erro/log e não entra no secret registry da aba (segredo continua
  só em `vault_fill`/`fill_secret`/`vault_totp`). Lease gate inclui `act`,
  `vault_fill` e `vault_totp` (`48805e8`). Round-trip medido `67d0eb5`:
  **58/58 = 100%** dos nós acionáveis (16 roles, denominador contado, Chrome real
  loopback) — fixture benigna, sem re-render; não promete a mesma taxa na web real.
  Nenhum CSS/JS derivado da página: alvo por backend id e funções fixas em isolated
  world.
- **Telemetria do Pack sem segredo por construção (P1-13):** `rowser-pack` emite só
  ids Swarm (`hunt/raptor/browser_context/target/task`), outcome e duração — nenhum
  campo de texto livre; mensagem de executor/valor de página não tem como vazar
  (teste canário). A tool `hunt` (P1-09) está registrada atrás da flag: valida tudo
  antes de spawnar, **sem `eval`/`steps`/JS nem campo de segredo** (task só tem
  `id`/`url`/`flank`; URL com `vault://`/credencial recusada) e destrói os Raptors
  da chamada no cleanup.
- **P0 do `execute` fechado com qualificação (P0-R3):** ver §2/§6 — a guarda cobre os
  caminhos de avaliação do chamador de script; `execute` segue **não** sendo
  superfície segura para segredo preenchido na aba (afirmar apenas "aberto" ou
  "seguro" sem qualificar está desatualizado).

## 8. HumanControl / Flare Handoff (mergeado atrás de flag @ `3cc43c1`)

> Fonte: crate `rust/crates/rowser-stream` **mergeada na integração @ `3cc43c1`**
> (P1 `86833c0` sobre o P0 `1abf27f`, base `c523906`; wire do relay `659309c`) e a tool `human_control` do relay
> (`browse-relay/src/human_control.rs`, atrás da flag Rowser). **Sem deploy**; a
> superfície default (35 tools, protocolo v3) não muda com a flag OFF. Contrato de
> produto: [`HUMAN-CONTROL.md`](HUMAN-CONTROL.md); decisão: ADDENDUM §7.2.

### 8.1 Credenciais e escopo

- **Token de takeover:** `rstr1.<payload-b64url>.<mac-b64url>`, HMAC-SHA256
  domain-separated (`rowser-stream-token-v1`), bind
  `(raptor_id, tab_id, origin, challenge_id, kind, exp_unix, jti)`. Single-use: o `jti` é
  gasto **só** na verificação bem-sucedida; scope/kind/expirado errado não gasta o token.
- **TTL:** auth default 60 s, clamp 1–300 s; resume default 120 s (também clampado no mint).
- **Ticket rotativo:** cada `auth`/`resume` bem-sucedido devolve um **novo** `resume_token`
  (só na resposta `auth_ok`); o anterior morre no uso. Replay é recusado.
- **Renovação da capability (p4-core `00ddb3e`):** `take_over` em lease `Paused` sem
  controlador com `Auth` expirado emite novo token single-use (1..300 s) e **supersede** o
  anterior, que nunca autentica de novo mesmo não expirado; audita `auth_renewed` (campos
  fechados) e **não** move o deadline da pausa. Entrega continua OOB; o token nunca aparece na
  tool/erro/log.
- **Entrega do capability pelo relay:** a tool `human_control` **nunca** devolve o token. Ele
  fica em memória para entrega out-of-band (`take_pending_token`, gancho interno de
  painel/teste, uso único; ou webhook de metadata configurado por env) e é descartado no
  release/revogação. Nem o output do tool, nem o audit, nem eventos/erros o carregam.
- **Escopo mínimo:** lease/token por **Raptor + aba + origem + challenge**; nada de perfil
  inteiro. O servidor só autentica sessão que ele mesmo registrou; claims cruzados no auth são
  recusados sem gastar o `jti`; a origem é comparada byte-a-byte no bind.
- **Revogação/rate-limit:** `release`/`revoke`/`fail`/`expire` revogam o challenge na hora;
  > 5 falhas por challenge em 10 s → `rate_limited` antes de verificar.
- **Falha genérica:** `Display` de `StreamError` é sempre "human control request refused";
  o código estável (`auth_failed`, `rate_limited`, `busy`, `expired`, `revoked`,
  `invalid_transition`, `not_found`, `bad_request`, `paused_for_human`, `internal`) não carrega
  token, bind, texto ou frame.

### 8.2 Auditoria e logs

- `AuditRecord {at_unix, challenge_id, raptor_id, tab_id, origin, event, outcome}` — **só
  metadados** (cap 10k, em memória); `event` é um rótulo fechado
  (`start|take_over|auth|resume_auth|auth_renewed|release|revoke|fail|expire|disconnect|auth_failed`).
  O `PauseJournal` (p4-relay) guarda só ids/origin/kind/ttl/deadline em arquivo 0600 atômico,
  sem token/segredo/texto; a reconciliação (p4-core) fecha o terminal uma vez nas duas trilhas.
- `StatusEvent` (`protocol: 1`) carrega ids/estado/timestamp/outcome; nunca token, texto, cookie
  ou frame. `StreamMetrics` (RA-STREAM-07, `1f7f178`) expõe só contadores agregados
  (`frames_sent`/`dropped_frames`/`coalesced_frames`/`status_dropped`) no status JSON aditivo — metadata-only.
- Token/key têm `Debug` redigido e `zeroize` no drop; `IssuedToken` não implementa `Display`.
  Nenhum caminho do crate loga o valor do token ou o texto digitado.
- Frames são pixels (não DOM); o crate não serializa cookies/tokens/URLs com credencial. O
  registry anti-egresso e o scrub do relay (§2) continuam valendo fora do crate.

### 8.3 Campos sensíveis e B10

- Campo `type=password` renderiza mascarado por padrão no browser.
- **B10** (senha revelada bloqueia captura) é gate do relay (§2). **Atualização p4-relay
  (`8304a9c`):** o `rowser-stream` ganhou `FrameGate`; o relay injeta o guard B10 antes de
  registrar e por frame (`stream_b10`, Chrome real) — mascarado flui, revelado não publica, re-mascarado
  retoma. Limite restante: no screencast nativo o Chrome já compôs o frame internamente; o gate
  limita a **publicação**, não a composição, e não existe mascaramento de pixel "por conta"
  (pixel não é redigido). Custo por frame com alvo de senha registrado (roundtrips CDP) segue sem
  contador.
- O buffer de composição de IME nunca é ecoado em evento/log.

### 8.4 Limites honestos (crate mergeada; produto pendente)

| Limite | Efeito | P1 |
|---|---|---|
| Token/key/lease/audit/pending em memória | restart perde replay cache, leases e capability pendente; chave HMAC é do chamador | chave via OpenBao/rotação + cache durável (H7-13) |
| 2ª conexão de operador | `auth` com controlador ativo → `busy` **sem gastar** o token; `resume` (ticket rotativo) substitui explicitamente o controlador, a conexão antiga recebe `substituted` e é fechada | política/UX por operador e auditoria de quem assumiu (H7-04) |
| Humano desconecta | graça default 5 s: resume dentro dela continua `human_active`; sem resume → `failed` com outcome **`human_disconnected`**, credenciais revogadas e notifier | teste de caos de rede + retomada de `seq`/credit (H7-03) |
| Expiração | timer real no servidor é autoritativo; checagens preguiçosas de clock (segundos) podem atrasar ~1 s; **p4-core:** a renovação do `Auth` no `take_over` não move o deadline da pausa | deadline único em ms, sem race |
| `GatedTab` | cobre a superfície semântica `TabDriver` (provado nos testes do crate). **p4-relay @ `8304a9c`:** `GatedTab::protocol_send` checa o lease; o dispatch do relay recusa tools de página durante a pausa (allowlist mínima: `human_control`, `tabs`, `status`, `lease`, `destroy_raptor`) e `protocol_driver` recusa o CDP cru de ax/act/imprint (`protocol_send_gate`, Chrome real). **p4-core @ `00ddb3e`:** `GuardedTabDriver::protocol_send`/`check_paused` fecham o raw CDP no driver e `RelayBrowser::check_lease` fecha o `execute` aninhado (`nested_execute_gate`, Chrome real) | **resta** que o `execute` real não é linkado nos testes do relay (`browse-script` não é dev-dep) e `foreground`/`bringToFront` dentro de script não passam por `check_lease` (pré-existente; H7-09 parcial) |
| Transporte | WS loopback/JPEG, sem TLS; sem WebRTC/QUIC | ingress autenticado/WebRTC só com gatilho |
| Captura | full screencast por default; `register_tab_cropped` usa `Page.captureScreenshot` com `clip` (piso do compositor ~46 ms, não é vídeo contínuo) | pipelining/medição de fps do crop (H7-02) |
| `rowser-flare` | unificado ao `HumanControl` via `FlareActor` @ `8304a9c` (dono único do lease; `EventLog` é a trilha; token do flare out-of-band); **p4-core:** `reconcile` fecha o terminal verdadeiro nas duas trilhas | TTL token × pausa mitigado por renovação sob demanda; sink de auditoria exportável pendente |

O `handoff` por aba (§3) continua sendo o fallback operacional enquanto a fase 7 não estiver
integrada; nada nesta seção liga capability/lease/registry por conta própria.
