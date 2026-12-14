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
