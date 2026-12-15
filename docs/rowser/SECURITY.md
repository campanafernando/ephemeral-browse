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
| `execute` (QuickJS) | guardas por tool interna + lease; **gap P0** abaixo. |

- `fill_secret` recheca frame/generation no instante do fill (TOCTOU) e resolve 1× mesmo com retry.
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

## 5. Auditoria

- Adapter registra 1 linha JSON por resolve (`ts, jti_hash, ref, origin, tab, fh, outcome,
  upstream_status, uses_left`) — nunca valor. Painel audita `capability mint` e ações de segredo.
- Relay registra `tool.error|outcome|slow` sem ref por fill. Gaps atuais: sem `session_id` no
  audit do adapter, mint sem `jti_hash`, registry perdido em restart; Rowser deve adicionar
  `raptor_id/session_id/hunt_id/imprint_id` sem valor.

## 6. Gaps conhecidos (honestos)

| Gap | Status |
|---|---|
| `execute` code-mode `page.evaluate` não consulta registry de segredo preenchido (fura a recusa do `eval`) — **P0** | aberto no fork base; fechar antes de portar/aliases (`secrets-llm.md §7`). |
| Enforcement de capability não ligado em prod (relay/adapter default off) | aberto; decisão/janela do operador. |
| Replay cache do adapter é em-processo (janela após restart dentro de `exp`) | risco conhecido. |
| Registry por aba em memória: perdido em restart; valores em plaintext no processo | risco conhecido; `zeroize`/estado ligado à Fase 5. |
| Screenshot/recording/HITL crops guardam só senha revelada, não campo `type=text` preenchido | pixels não são redigidos por design. |
| `demonstrate` redige só `type=password` | usar só quando não há segredo em outros campos. |
| Updater: sem `OPENCODE_BROWSER_RELEASE_SERVICE`, nenhuma rede/instalação (Fase 0) | implementado e testado. |
| Imprints só em memória do processo + **sem IndexedDB** (chave process-local sem env) | integração atrás de flag; restart perde envelopes/chave — persistência é pendência (ver §7). |
| Proxy do Flank sem auth 407/PAC/`proxyRef` no driver (só `--proxy-server`) | protótipo da fase 1 provou `Fetch`/407 em teste; driver integrado não implementa — hardening em lane separada. |
| Fill TOTP não wired (crate + helper interno apenas) | `rowser-vault` integrada como lib; nenhum código TOTP sai das tools atuais. |
| Flare: token interno best-effort por chamada; sem WebRTC/QUIC; ator da crate não wired | pausa visível é o `handoff` atual por aba (§7). |

## 7. Tools Rowser opt-in (atrás de flag)

Detalhes em [`INTEGRATION.md`](INTEGRATION.md). Nada aqui muda o default:
sem `OPENCODE_BROWSER_ROWSER_TOOLS=1` / `ROWSER_TOOLS=1` nenhuma tool nova é
registrada (6 tools do relay; 35 MCP com Labs off / 36 registradas).
Registry anti-egresso (§2), capability (§1) e lease seguem **default off /
como estavam** — as tools novas não ligam nada disso por conta própria.

- **`ax_snapshot` nunca emite `value`:** o nó coletado carrega só
  ref/backend_node_id/role/name (truncado a 100 chars)/state/bounds; valor de
  campo (incl. senha) nem é lido para a saída. Os modos `compact`/`ax` leem a
  árvore via `protocol_send`, não pela tool `snapshot` (só `mode:"aria"`
  delega a ela). O scrub pós-chamada do relay (§2) continua valendo.
- **`imprint_save`/`imprint_clone` cifrados:** ChaCha20-Poly1305, nonce
  aleatório por save, AAD `{imprint_id}|{origin}|1`, `sha256` do ciphertext
  verificado antes de decifrar (chave errada ou adulteração de
  ciphertext/nonce/sha256/AAD falha fechado). Chave de 32 bytes via env
  `OPENCODE_BROWSER_IMPRINT_KEY` ou process-local; envelope só em memória
  (sem disco), plaintext zerado após cifrar/decifrar, retorno só com
  contagens/hash. Captura exige aba direct Raptor — aba de extensão/perfil do
  operador é recusada. **Limites:** restart perde envelopes (e a chave quando
  process-local); **IndexedDB não capturado**.
- **`vault_fill` delega `fill_secret`:** mesmos args/contexto/saída, mesma
  resolução cega e guardas da tool registrada — não é um caminho novo de
  segredo. `rowser-vault` (TOTP/`SecretValue`) entra como lib/helper interno;
  **fill TOTP não está wired** e nenhum código TOTP sai destas tools.
- **`request_flare`:** pausa visível é o `handoff` do relay por aba (irmãos
  seguem). Um token single-use interno da `rowser-flare` é cunhado e verificado
  na mesma chamada (chave process-local, bind raptor/tab/origin, TTL curto
  clampado a 300 s) — **nunca retornado nem logado**, e é best-effort (falha de
  mint não vaza nada nem derruba a chamada). Sem WebRTC/QUIC: transporte
  deferido; ator de pausa da crate não wired.
- **`spawn_raptor`/`destroy_raptor`:** processo Chromium headless próprio por
  Raptor, DevTools em porta efêmera local (`--remote-debugging-port=0`, canal
  WS local sem TLS), perfil temporário único. Falha de launch ou da primeira
  aba mata o processo e remove o perfil; `destroy_raptor` encerra
  abas/processo e remove o perfil. Proxy do Flank vai por `--proxy-server` e só
  é reportado como `"configured"` (userinfo nunca ecoa).
- **Continua aberto:** o gap **P0 do `execute`** (§2/§6) — nada da integração
  Rowser o fecha; não tratar `execute` como superfície segura para segredo
  preenchido na aba até fechar aquele item.

## 8. HumanControl / Flare Handoff (protótipo P0)

> Fonte: crate `rust/crates/rowser-stream` (branch `rowser-stream` @ `1abf27f`; base
> `c523906`). **Não integrado** ao relay/MCP e sem deploy; a superfície default (35 tools,
> protocolo v3) não muda. Contrato de produto: [`HUMAN-CONTROL.md`](HUMAN-CONTROL.md);
> decisão: ADDENDUM §7.2.

### 8.1 Credenciais e escopo

- **Token de takeover:** `rstr1.<payload-b64url>.<mac-b64url>`, HMAC-SHA256
  domain-separated (`rowser-stream-token-v1`), bind
  `(raptor_id, tab_id, origin, challenge_id, kind, exp_unix, jti)`. Single-use: o `jti` é
  gasto **só** na verificação bem-sucedida; scope/kind/expirado errado não gasta o token.
- **TTL:** auth default 60 s, clamp 1–300 s; resume default 120 s (também clampado no mint).
- **Ticket rotativo:** cada `auth`/`resume` bem-sucedido devolve um **novo** `resume_token`
  (só na resposta `auth_ok`); o anterior morre no uso. Replay é recusado.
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
  (`start|take_over|auth|resume_auth|release|revoke|fail|expire|auth_failed`).
- `StatusEvent` (`protocol: 1`) carrega ids/estado/timestamp/outcome; nunca token, texto, cookie
  ou frame.
- Token/key têm `Debug` redigido e `zeroize` no drop; `IssuedToken` não implementa `Display`.
  Nenhum caminho do crate loga o valor do token ou o texto digitado.
- Frames são pixels (não DOM); o crate não serializa cookies/tokens/URLs com credencial. O
  registry anti-egresso e o scrub do relay (§2) continuam valendo fora do crate.

### 8.3 Campos sensíveis e B10

- Campo `type=password` renderiza mascarado por padrão no browser.
- **B10** (senha revelada bloqueia captura) é gate do relay (§2) e **não** está integrado ao
  crate P0: o frame vem do screencast do driver, como no fallback atual. Antes de stream/gravar
  em produção, a integração deve consultar o B10; não existe mascaramento de pixel "por conta"
  (pixel não é redigido).
- O buffer de composição de IME nunca é ecoado em evento/log.

### 8.4 Limites do P0 (honestos)

| Limite | Efeito | P1 |
|---|---|---|
| Token/key/lease/audit em memória | restart perde replay cache e leases; chave HMAC é do chamador | chave via OpenBao/rotação + cache durável (H7-13) |
| 2ª conexão com resume válido | também dirige o lease; múltiplos operadores não arbitrados | arbitragem/`4410` explícito (H7-04) |
| Humano desconecta | lease permanece `human_active` até release/expiração; sem `reason:"disconnected"` | transição explícita + fallback (H7-03) |
| Expiração lazy | deadline só é aplicado em `expire_due`/API; sem timer de fundo | timer + evento imediato |
| `GatedTab` | cobre a superfície semântica `TabDriver`; leituras passam; `protocol_send` cru segue a delegação atual do `GuardedTabDriver` | camada relay fecha o caminho cru na integração (H7-09) |
| Transporte | WS loopback/JPEG, sem TLS; sem WebRTC/QUIC | ingress autenticado/WebRTC só com gatilho |
| Captura | viewport cheio; crop é metadata; sem pixel-crop server-side | `view=crop` medido (H7-02) |
| `rowser-flare` | não usada (bind sem `challenge_id`); `HumanControl` tem token próprio | unificar token/ator (H7-14) |

O `handoff` por aba (§3) continua sendo o fallback operacional enquanto a fase 7 não estiver
integrada; nada nesta seção liga capability/lease/registry por conta própria.
