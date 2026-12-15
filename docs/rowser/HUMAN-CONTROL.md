# Rowser — HumanControl (controle humano nativo) — contrato de produto e referência

> **Status real (2026-12-15, pós-merge/evolve/integração):** crate
> `rust/crates/rowser-stream` **mergeada na integração @ `3cc43c1`** (wire do relay
> `659309c`; era protótipo P0 `1abf27f` + evolução P1 `86833c0`, base `c523906`) e tool
> **`human_control` no relay/MCP atrás da flag Rowser**
> (`browse-relay/src/human_control.rs`). Sem deploy e sem tocar o browser vivo;
> **35 tools MCP e protocolo v3 intactos** com a flag OFF na superfície default.
> O que está no crate+relay: pump de input coalescido com **p95 assertado ≤250 ms**
> (medido 54–71 ms), graça de desconexão (`human_disconnected`/resume), arbitragem
> multi-operador (`busy`; resume substitui), pixel-crop
> (`register_tab_cropped` + `Page.captureScreenshot{clip}`), `WebhookNotifier` + CLI
> `rowse-stream`/`contract_json`, entrega do token **out-of-band**
> (`take_pending_token`/webhook — nunca no output/audit/erro da tool) e StreamServer
> loopback. Pós-p4-relay (`8304a9c`, ver [`FLARE-AUDIT-TUNNEL.md`](FLARE-AUDIT-TUNNEL.md) §8):
> B10 wired no stream (`FrameGate`), gate `protocol_send` fechado no dispatch do relay
> (allowlist; limite `execute` aninhado/`GuardedTabDriver`), `request_flare` unificado ao
> `HumanControl` (`FlareActor`), `PauseJournal` durável 0600 local para pausas.
> Pós-p4-core (`00ddb3e`, §8.8 do mesmo doc): o gate fechou também no driver
> (`GuardedTabDriver::protocol_send`/`check_paused`) e no `RelayBrowser::check_lease` do
> `execute` aninhado; `take_over` em lease `Paused` com capability expirada renova o token
> single-use (`view:"renewed"`/`token_renewed`, entrega OOB; o anterior é superseded);
> audit ganhou `auth_renewed`/`disconnect` e o terminal é reconciliado. `PauseJournal`
> metadata-only. O `browse-script` real não é linkado nos testes do relay (seam
> `check_lease` provado com relay/Chrome reais).
> Limites honestos seguem em §13: token out-of-band sem painel, lease/audit em memória
> (+ journal single-host), WS/JPEG sem TLS (sem WebRTC), OOPIF/IME/touch real não exercitados.
> Evidência marcada como **[E]** medida, **[C]** lida no código ou **[P]**
> proposta — o mesmo critério da nota [`STREAM-RESEARCH.md`](STREAM-RESEARCH.md).
>
> **Fonte da decisão:** `ADDENDUM-browser-x-brand.md` §7, §7.1 e §7.2 (decisão do operador,
> 2026-12-15). Pesquisa/design e ADRs: [`STREAM-RESEARCH.md`](STREAM-RESEARCH.md). Estado do
> engine e das fases: [`ARCHITECTURE.md`](ARCHITECTURE.md), [`ROADMAP.md`](ROADMAP.md),
> [`SECURITY.md`](SECURITY.md).

## 1. Decisão: o humano é ator nativo do motor

O controle humano (CAPTCHA/2FA/consentimento/controle manual) **não** é uma transmissão externa
("screencast/MJPEG de um forwarder separado"). É um ator de primeira classe da sessão/Raptor, no
mesmo pipeline que o agente já usa:

- mesmo `TabDriver`/render/viewport, mesmo input CDP (`Input.dispatch*`), mesmo isolamento
  (`BrowserContext`/Flank), mesma pausa Flare e mesmo lease;
- a API/UX fala **"assumir o controle"** (`take_over`) e **"devolver o controle"** (`release`);
- o transporte (WS/JPEG hoje, WebRTC/pipe local no futuro) é **detalhe interno**, nunca
  "stream de vídeo" na superfície pública;
- `captcha-drag` do mirror-forwarder (`browser-stream`/painel) é **ponte temporária** até a
  engine nativa; o `handoff` por aba continua sendo o fallback atual.

Consequência de desenho: `HumanControl`/`SessionLease` vivem no motor (crate `rowser-stream`
neste P0; destino `browse-core`/`browse-cdp`/`rowser` na integração), com testes de
takeover/release, input fiel e isolamento entre Raptors.

## 2. Estados observáveis

Cadeia de produto (evento por transição, `protocol: 1`):

```text
running → challenge_detected → handoff_requested → paused
        → human_active → verifying → resumed | failed | expired
```

| Estado | Significado | Quem age | `agent_paused` |
|---|---|---|---|
| `running` | sem desafio; pré-lease | agente | não |
| `challenge_detected` | desafio detectado na sessão/Raptor | agente (até pedir takeover) | não |
| `handoff_requested` | credencial do humano cunhada; humano ainda não conectou | agente/humano | **sim** |
| `paused` | agente pausado só neste lease | humano | **sim** |
| `human_active` | humano conectado e dirigindo | humano | **sim** |
| `verifying` | controle devolvido; verificação do desafio em curso | motor/agente | **sim** |
| `resumed` | controle de volta ao agente (terminal) | agente | não |
| `failed` | revogado/erro humano (terminal) | — | não |
| `expired` | deadline de pausa/token venceu (terminal) | — | não |

Notas do protótipo (verificáveis em `rust/crates/rowser-stream/src/state.rs`):

- `begin_challenge` cria o lease já em `challenge_detected`; `running` é o estado pré-lease do
  enum, aceito por `take_over`.
- `take_over` emite `handoff_requested` e `paused` (duas transições) antes de devolver o token.
- `authenticate` (auth ou resume) marca `human_active` e devolve o próximo ticket de resume.
- `release` emite `verifying` e `resumed` e revoga todas as credenciais do challenge.
- irmãos **não** pausam: o lease é por `(raptor_id, tab_id, origin)`; há no máximo um lease não
  terminal por essa chave (`begin_challenge` → `busy`).
- `verifying` no P0 é transição de estado, não uma verificação real do captcha; a verificação
  automática (`challenge::detect`) é integração P1.
- expiração tem **timer real no servidor** desde a evolução P1 (`86833c0`); checagens
  preguiçosas (`expire_due()`/`state()`/…) continuam existindo e o clock em segundos pode
  atrasar ~1 s um evento, mas o timer é autoritativo (ver §10).
- **desconexão (P1):** queda do WS controlador sem release abre uma graça (default 5 s).
  Resume dentro da graça continua `human_active` com ticket rotativo novo; sem resume o lease
  termina `failed` com outcome **`human_disconnected`**, credenciais revogadas e notifier
  disparado.
- **multi-operador (P1):** uma 2ª `auth` com controlador ativo recebe `busy` **sem gastar** o
  token; `resume` é a reconexão sancionada e **substitui** explicitamente o controlador (a
  conexão antiga recebe `substituted` e é fechada).
- **renovação de capability (p4-core, `00ddb3e`):** em lease `Paused` sem controlador e com a
  capability `Auth` expirada/ausente, `take_over` emite um novo token single-use (o anterior é
  superseded e nunca autentica de novo) e audita `auth_renewed`; o deadline da pausa **não**
  muda. O token renovado continua OOB (`take_pending_token`/webhook), nunca no output da tool.
  A desconexão do controlador audita `disconnect` (`grace_started`/`human_disconnected`).

## 3. Credenciais: capability single-use + ticket rotativo

Código: `rust/crates/rowser-stream/src/token.rs`; emissão/uso em `state.rs`.

| Item | Contrato P0 |
|---|---|
| Formato | `rstr1.<payload-b64url>.<mac-b64url>`; HMAC-SHA256 domain-separated `rowser-stream-token-v1` |
| Bind | `(kind, raptor_id, tab_id, origin, challenge_id, exp_unix, jti)` — todos comparados na verificação |
| TTL | auth: default **60 s**, clamp **1..300 s**; resume: default **120 s** (também clampado no mint) |
| Single-use | `jti` gasto só na verificação bem-sucedida; scope/kind/expirado errado **não** gasta o token |
| Rotação | cada `auth`/`resume` bem-sucedido devolve **um novo** `resume_token`; o anterior morre no uso |
| Renovação (p4-core) | `take_over` em lease `Paused` sem controlador com `Auth` expirado emite novo token single-use (1..300 s, `timeoutSeconds`) e **supersede** o anterior, que nunca autentica de novo mesmo não expirado; audita `auth_renewed`; o deadline da pausa não muda; entrega OOB |
| Revogação | `release`/`revoke`/`fail`/`expire` revogam o challenge na hora; novas autenticações falham; o `release` vindo do cliente encerra a conexão; o hub de frames para no `unregister`/`shutdown` |
| Rate-limit | > **5** falhas por challenge em **10 s** → `rate_limited` antes de verificar |
| Entrega | token viaja só na resposta `auth_ok`/`take_over`; **nunca** em audit, evento, erro ou log |
| Escopo | Raptor + aba + origem + challenge; um servidor só autentica sessão que ele mesmo registrou |

O P0 **não** usa `rowser-flare`: o bind daquela crate não carrega `challenge_id` (avaliado e
descartado no protótipo). O desenho é o mesmo (HMAC, single-use, TTL, replay cache, revogação);
unificar as duas crates é item P1.

## 4. Entrada nativa completa

Implementação: `src/inject.rs` (CDP) + `src/server.rs` (wire) + `src/coords.rs` (mapeamento).
Todo input chega ao **mesmo driver** do agente; o caminho do humano não usa o `GatedTab`.

| Entrada | Wire (texto JSON) | Mapeamento CDP | P0 |
|---|---|---|---|
| pointer down/move/up/cancel | `{"type":"pointer","phase":"down|move|up|cancel","x","y","client_width","client_height","button","buttons","modifiers","click_count"}` | `mousePressed/mouseMoved/mouseReleased` via `TabDriver::pointer`; `down` emite um move antes para posicionar hover | **sim** |
| drag | mesma sequência `down` → `move`… → `up` | interpolação de até **16 px** por passo a ~**8 ms** + tempo do dispatch CDP; `cancel` solta no último ponto | **sim** |
| hover | `move` sem botão | coalescência latest-only ≥ **8 ms** | **sim** |
| wheel | `{"type":"pointer","phase":"wheel","delta_x","delta_y"}` | `PointerEvent::Wheel` | **sim** |
| teclado | `{"type":"key","down","key","code","text","modifiers"}` | `KeyEvent` (VK/code/text/modifiers) | **sim** |
| texto/IME | `{"type":"text","text"}` / `{"type":"ime","text","selection_start","selection_end"}` | `insert_text` / `Input.imeSetComposition` (fallback `insert_text`) | **sim** (contrato/fake; composição real de SO não testada) |
| touch/pinch | `{"type":"touch","phase","points":[{x,y,id}]}`; `pointer_type:"touch"` para 1 ponto | `Input.dispatchTouchEvent` com N pontos; fallback mouse para 1 ponto | **sim** (contrato/fake; device real não testado) |
| foco | `{"type":"focus"}` + foco no auth | `Page.bringToFront` | **sim** |

Regra de ouro: **o cliente nunca calcula DPR**. Ele manda coordenada relativa ao display do crop
(0..client_width/height) e o servidor resolve.

## 5. Cadeia de coordenadas (uma única verdade)

```text
ponto do cliente (display do crop, 0..client_width × 0..client_height)
  → razão 0..1 (clamp no P0)
  → crop CSS: x = crop.x + rx·crop.width, y = crop.y + ry·crop.height
  → CSS px do viewport → Input.dispatch* (CDP usa CSS/DIP)
  → device px = css · dpr · page_zoom   (somente metadata do frame)
```

- `register_tab` serve o **viewport inteiro** (screencast); `register_tab_cropped` (P1,
  `86833c0`) captura só a região com `Page.captureScreenshot{clip}` e mapeia input ao crop.
  `crop` também vai no header em ambos. Não há resize dinâmico de viewport.
- O Flank do motor fixa `deviceScaleFactor: 1, mobile: false`
  (`browse-cdp/src/browser.rs:519`), então hoje a cadeia é identidade; `ViewMapping` já carrega
  `dpr`/`page_zoom` e `css_to_device` para quando o Flank evoluir.
- Zoom/fullscreen no cliente é transformação de **view**; o ponto enviado é sempre normalizado ao
  crop. P0 faz clamp de ponto fora da área; o contrato de pesquisa propunha recusar 0..1 fora da
  faixa — decisão fica para o P1.
- A base existente já prova a dobra de DPR/zoom no `hitl` (`dip_clip` e clique por `fx/fy` em
  `browse-page/src/hitl.rs`); o P0 reusa o mesmo racional.

## 6. Crop regional e zoom (P0 × P1)

| Peça | P0 (`1abf27f`) | P1 (`86833c0`) |
|---|---|---|
| Crop | **metadata** (`FrameHeader.crop` + `ViewMapping`) e input limitado à região | `register_tab_cropped` captura com `clip` no servidor e mapeia input ao crop |
| Zoom/fullscreen | transformação no cliente | transformação no cliente (zoom regional server-side segue backlog) |
| Frame | viewport cheia (screencast 20 fps q70; fallback screenshot 200 ms) | full screencast × crop por `captureScreenshot{clip}` (~100 ms/10 fps configurável; piso do compositor ~46 ms **[E]**, não é vídeo contínuo) |
| Privacidade | humano vê o viewport inteiro no P0 | crop disponível; `view=crop` como default de produto segue decisão pendente |

O crop é best-effort em fps (poll de screenshot): para fluidez de vídeo use o full
screencast; para privacidade/região use o crop. Medição do piso está no report da lane e no
E2E `e2e_crop_capture_region_and_input_mapping` (frame JPEG real, header do crop e pointer
mapeado ao centro do quadrante).

## 7. API interna e WS v1

### 7.1 Superfície pública (interna)

Fonte: `src/lib.rs`; a API fala só takeover/release.

| Tipo | Papel |
|---|---|
| `HumanControl` | leases, estados, tokens, broadcast de status, audit; `begin_challenge`, `take_over`, `take_over_for`, `authenticate`, `release`, `revoke`, `fail`, `expire_due`, `state`, `ensure_agent_allowed`, `subscribe`, `audit` |
| `GatedTab` | `TabDriver` do agente com escrita recusada (`Refused("paused_for_human")`) enquanto o lease pausa; leituras passam; irmãos intactos |
| `StreamServer` | bind loopback `127.0.0.1:0`; `serve_on`; `register_tab` (screencast CDP real) / `register_tab_cropped` (screenshot com `clip`) / `register` (hub manual p/ teste); `shutdown` |
| `FrameHub` | hub latest-only (`watch`), `seq` monotônico, `spawn_for_tab` (screencast + fallback), `spawn_for_tab_cropped`, `stop` |
| `HandoffNotifier`/`WebhookNotifier` | evento `HandoffEvent` só de metadados; webhook HTTP opcional com HMAC-SHA256 (`X-Rowser-Signature`), timeout e falha best-effort |
| `ViewMapping`/`Crop` | crop CSS, viewport, DPR/zoom; `client_to_css`, `css_to_client`, `css_to_device` |
| `TokenService` | mint/verify/revoke, replay cache, rate-limit |
| `TabInjector`/`InputInjector` | injeção CDP real; trait permite fake determinístico nos testes |

### 7.2 WS v1 (detalhe de transporte)

- Primeiro frame de texto: `{"protocol":1,"type":"auth"|"resume","token":…}` (+ claims opcionais
  `raptor_id`, `tab_id`, `origin`, `challenge_id`; claim divergente do bind é recusado **sem**
  gastar o token). Timeout de auth: 5 s.
- `auth_ok`: `{protocol, type, challenge_id, raptor_id, tab_id, origin, state, resume_token,
  resume_expires_unix}` — o ticket rotativo viaja **só** aqui.
- Server→client: texto `status`/`error`/`pong`; binário
  `[u32 BE header_len][FrameHeader JSON][JPEG]`.
- `FrameHeader`: `protocol`, `type:"frame"`, `seq`, `at_unix_ms`, `viewport_width/height`,
  `device_width/height?`, `device_pixel_ratio`, `crop`, `fallback`.
- Client→server: `ack{seq}`, `pointer`, `key`, `text`, `ime`, `touch`, `focus`, `ping`,
  `release`.
- Backpressure: janela de ack **8**, fila de saída **32**, `watch` latest-only, `try_send` →
  descarta frame, nunca bloqueia o hub; input nunca espera frame.
- Erros: texto `{"protocol":1,"type":"error","code":"…"}` com códigos estáveis
  (`auth_failed`, `rate_limited`, `busy`, `expired`, `revoked`, `invalid_transition`,
  `not_found`, `bad_request`, `paused_for_human`, `substituted`, `internal`); `Display`
  genérico, sem token. Close codes numéricos (`44xx`) do contrato de pesquisa continuam backlog.
- `busy` (P1): 2ª `auth` com controlador ativo, checado antes do `verify` e rechecado depois
  (corrida), sem gastar o token. `resume` substitui o controlador; a conexão antiga recebe
  `error/substituted` na próxima mensagem e é fechada.
- Desconexão (P1): sem resume dentro da graça → `failed/human_disconnected` + revogação; o
  `StatusEvent` (`protocol:1`, ids/estado/timestamp/outcome) e o audit registram o fato sem
  conteúdo.
- `protocol::contract_json()` publica o schema v1 (transporte, auth, mensagens, fases do
  pointer, frame/ack, estados, códigos e limites); a CLI `rowse-stream` expõe
  `protocol`/`states`/`--version`.
- Conexão é loopback (sem TLS); exposição remota exige o transporte/ingress da integração.

## 8. Superfície de produto: SDK, CLI, eventos e webhook

| Peça | Estado no crate+relay (`3cc43c1`) | Alvo de produto |
|---|---|---|
| SDK | não existe | `browser.handoff.request()`, `.takeOver()`, `.release()`, `on("handoff.state")` |
| CLI | `rowse-stream` (`--version`, `protocol`, `states`, `--help`) | `rowser handoff request|status|release --raptor …` |
| MCP | tool `human_control {action: request|take_over|release|status}` registrada atrás da flag Rowser (`browse-relay/src/human_control.rs`, merge `659309c`/`3cc43c1`); `request_flare` segue compatível | superfície `plain`/`all`; painel/UI do operador (entrega do token out-of-band via `take_pending_token`/webhook) |
| Eventos | `StatusEvent` `protocol:1` no broadcast + repasse ao cliente do challenge; `contract_json` | stream SSE/webhook + eventos versionados (`contract:1`) |
| Webhook | `WebhookNotifier` opcional (HMAC-SHA256, só metadados, best-effort) | `handoff.requested` / `handoff.resolved` assinados no canal de produto |
| Notificação | webhook do crate | painel/Telegram/e-mail como canais, sem conteúdo sensível |
| UI | não existe | card "Rowser precisa de você", banner "Você está no controle", botão devolver |

Nada acima muda a superfície default: sem flag, continuam **35 tools MCP com Labs off / 36
registradas** e o protocolo v3.

## 9. UX, estados visuais, mobile e acessibilidade

Especificação de produto (P1; o P0 não tem UI):

| Estado | Superfície |
|---|---|
| `running` | nada visível |
| `challenge_detected` | badge discreto "desafio detectado" |
| `handoff_requested` | card "Rowser precisa de você" + botão **Assumir controle** |
| `human_active` | banner fixo **"Você está no controle"**, borda de foco, botão **Devolver controle**, `ESC` devolve |
| `verifying` | "verificando…" com spinner não bloqueante |
| `resumed` | toast "Controle devolvido ao agente" |
| `expired`/`failed` | "Sessão expirada — o agente segue com o handoff padrão" + motivo estável |

- **Mobile/touch:** toque e pinça; botão de devolver sempre alcançável; nada depende de hover.
- **Acessibilidade:** foco visível, contraste ≥ 4.5:1, `aria-live="polite"` nas transições,
  atalhos `Tab`/`Enter`/`ESC`, leitor de tela recebe **estado + instrução** (nunca pixels),
  respeito a `prefers-reduced-motion`. Um canvas de pixels exige uma camada DOM paralela de
  status/controles.
- **Feedback:** indicador claro de "você está no controle" e "controle devolvido"; nenhum texto
  de captcha/código/senha é ecoado na UI, em evento ou em log.

## 10. Erros, timeout, desconexão e fallback

| Situação | P0 | P1 (`86833c0`) |
|---|---|---|
| Timeout de pausa | default **600 s** (clamp 1..3600); expira no próximo `expire_due`/API | timer real autoritativo + evento `expired` |
| Timeout de token | auth default **60 s** (clamp 1..300); `expired` na verificação | idem (métrica segue backlog) |
| Humano desconecta | WS fecha e os forwarders morrem; lease **permanece `human_active`** até release/expiração | graça default **5 s** (clamp 10 ms..1 h): resume dentro dela continua `human_active`; sem resume → `failed/human_disconnected`, credenciais revogadas, notifier |
| Release | `verifying → resumed`, credenciais revogadas | confirmação opcional para 2FA/pagamento |
| Revogação/erro | `failed` com outcome estático (`revoked`, `human_error`, …) | idem + webhook |
| Fallback | `handoff` atual por aba continua existindo, **não** é chamado automaticamente pelo crate | fallback automático em `failed`/`expired`, mesmo outcome `resumed/timeout/cancelled` |
| Agente durante o handoff | irmãos seguem; escritas no lease pausado são recusadas | idem, com fila/retomada explícita |

O agente **não trava**: a chamada recebe o estado/evento e pode seguir com outros Raptors; o
Raptor pausado retoma no release/expiração.

## 11. Segurança e privacidade

- **Sem segredo no transporte de controle:** token, ticket, texto digitado, cookies e frames
  nunca entram em audit, evento, erro ou log. `IssuedToken`/`StreamKey` têm `Debug` redigido e
  `zeroize`; erros usam códigos estáticos.
- **Escopo mínimo:** lease/token por Raptor + aba + origem + challenge; cross-scope é recusado
  (inclusive claims cruzados no auth) sem gastar `jti`; servidor só aceita sessão registrada nele.
- **Revogação e rate-limit:** release/revoke/expire/fail revogam na hora; > 5 falhas/10 s por
  challenge → `rate_limited`.
- **Campos sensíveis:** `type=password` renderiza mascarado pelo browser; **B10** (senha
  revelada bloqueia captura) é gate do relay e foi integrado ao stream no p4-relay
  (`8304a9c`, `FrameGate` consultado antes da captura no poll/crop e antes da publicação no
  screencast nativo; `stream_b10` Chrome real). No screencast nativo o Chrome já compôs o frame
  internamente — o gate limita a publicação, não a composição; pixel não é redigido.
- **Frames são pixels, não DOM:** não serializar cookies/URLs com credencial; registry
  anti-egresso/scrub do relay continuam valendo fora do crate.
- **Rede:** bind loopback `127.0.0.1:0`, porta efêmera, sem TLS; nada exposto à rede. A tool
  `human_control` só aceita aba Raptor (nunca extensão/perfil) e confere `raptor_id`/`origin`
  contra a aba.
- **Auditoria:** `AuditRecord {at_unix, challenge_id, raptor_id, tab_id, origin, event, outcome}`
  (cap 10k, em memória), events `start|take_over|auth|resume_auth|auth_renewed|release|revoke|
  fail|expire|disconnect|auth_failed`; sem conteúdo. O `EventLog` do flare tem 7 campos fixos
  (`raptor_id,hunt_id,origin,ttl_seconds,event,outcome,at_unix_ms`) e o `PauseJournal` guarda só
  ids/origin/kind/ttl/deadline (metadata-only, 0600). Renovação de token não move o deadline da
  pausa e o token renovado não entra em nenhuma trilha.

## 12. Testes e evidências (P1 `86833c0`, merge `659309c`/`3cc43c1`)

Comandos (cwd `rust/`, `CARGO_TARGET_DIR` próprio, Chrome for Testing 159 via
`OPENCODE_BROWSER_CHROME`):

```bash
cargo test -p rowser-stream --locked -- --test-threads=1 --nocapture
cargo clippy -p rowser-stream --all-targets --locked -- -D warnings
cargo fmt -p rowser-stream -- --check
```

Resultado medido **[E]**:

| Frente | Evidência |
|---|---|
| Unit (lib) | 18 testes (token, coords, protocol, notify) |
| `tests/human_control.rs` | 8 testes: state machine/takeover/release/irmão; timeout/revoke; tokens single-use/TTL/scope/rate-limit; fake transport com frames, input, reconnect e sentinela de segredo fora do audit; pump coalescido; graça de desconexão; arbitragem multi-operador; notifier |
| `tests/e2e_slider.rs` | 2 testes com **Raptors headless reais**: slider (2 Raptors; exige `pointerdown`, ≥ 8 moves ≥ 80 ms, `pointerup` na faixa) e crop regional |
| `tests/cli.rs` | 1 teste dos 4 modos da CLI |
| E2E observado | A: 13 moves, span ≈ 110–150 ms, `__verified=true`; B intocado até o próprio drag; release devolve `resumed` e o `GatedTab` volta a aceitar pointer |
| Cross-scope | token A com claims de B → `error/auth_failed`; token A continua válido depois |
| Primeiro frame | ≈ **44 ms** após auth (2 Raptors, loopback) |
| Latência input→paint | **p95 assertado ≤250 ms** no E2E; 3 rodadas finais: **70,5 / 59,1 / 54,2 ms** (gate 64,9 ms), 13 moves, span 110–150 ms |
| Clippy/fmt | 0 warnings; fmt limpo |

**Leitura honesta da latência:** antes da evolução o p95 era **337 ms**, dominado pelos
`pointerup` que esperavam a fila de interpolação. O pump coalescido (último alvo, cadência por
deadline, `down/up/cancel` entre passos, flush orçado no `up`) derrubou o p95 para **54–71 ms**;
a margem ao gate de 250 ms é ~3,5×. Em container muito carregado a 1ª amostra de move após
`down` pode chegar a ~60–70 ms. O medidor é o E2E real, não um benchmark sintético.

**Pós-p4-core (`00ddb3e`, Chrome real onde o teste pede):** `browse-relay --test human_control`
**4 passed** (+1 renovação de TTL), `protocol_send_gate` **1**, `nested_execute_gate` **1**
(novo), `flare_unified` **2** (+1 reconciliação), `durable_reaper` **2**, `rowse_e2e` **1**;
`rowser-stream --lib` **21** (+1 supersede da capability) e `rowser-flare` **46**; clippy do
workspace `-D warnings` **0**. Detalhe em [`FLARE-AUDIT-TUNNEL.md`](FLARE-AUDIT-TUNNEL.md) §8.8.

## 13. Limitações e roadmap P1

Limitações honestas pós-merge (todas verificáveis no código/testes; a integração atrás da flag não removeu estes limites):

- Flush do `up` tem orçamento de 12 dispatches: num cliente grosseiro extremo os últimos ~2/3
  do caminho podem ser percorridos em lotes (o renderer pode coalescer em 1 frame); o ponto
  final é sempre exato e o caminho é monotônico, sem teleport para trás.
- Race de ~1 s entre o timer (ms) e checagens preguiçosas que convertem o clock em segundos.
- Controllers/graça em memória: restart perde estado.
- Crop é poll de `captureScreenshot` (piso ~46 ms): não é vídeo contínuo; full screencast é o
  modo `view=full`. DPR>1 no crop é só metadata hoje (Flank força `deviceScaleFactor 1`).
- `.getCoalescedEvents` não é usado; a contagem de moves é do evento top-level.
- Transporte só WS/JPEG; sem WebRTC/QUIC, gravação/replay ou resize dinâmico de viewport.
- Sem SDK/UI web/mobile ou acessibilidade; sem mascaramento de pixel de senha revelada (B10
  wired no stream limita captura/publicação; pixel não é redigido).
- Pós-p4-relay (`8304a9c`) e pós-p4-core (`00ddb3e`): `GatedTab::protocol_send` checa o
  lease; o dispatch do relay recusa tools que dirigem o tab durante a pausa (allowlist
  `human_control`/`tabs`/`status`/`lease`/`destroy_raptor`); `protocol_driver` recusa raw CDP;
  o `GuardedTabDriver::protocol_send`/`check_paused` do `browse-core` recusa writes e raw CDP; e
  `RelayBrowser::check_lease` aplica o mesmo gate ao `execute` aninhado (`nested_execute_gate`,
  Chrome real). **Limites:** o `execute` real não é linkado nos testes do relay (`browse-script`
  não é dev-dep de `browse-relay`; o seam `check_lease` é provado) e `foreground`/`bringToFront`
  dentro de script não passam por `check_lease` (pré-existente, não dirige a página) — pausa do
  lease ≠ sandbox total do agente.
- TTL token × pausa: mitigado por renovação sob demanda no `take_over` (p4-core); os knobs
  seguem separados (token 60 s default × pausa 600 s) e a renovação não é automática no connect.
- Entrega do token é out-of-band: sem painel integrado, o operador depende do webhook de
  metadata ou do gancho interno `take_pending_token` (o tool nunca devolve o capability).
- Token/lease/audit em memória: restart perde replay cache e leases; chave HMAC é do chamador
  (rotação/OpenBao é integração futura). Pós-p4-relay, `PauseJournal` persiste metadados mínimos
  das pausas (`challenge_id`/ids/origin/kind/ttl/deadline, 0600 atômico; sem token/segredo) para
  reapós-expiração após restart — arquivo local/single-host, sem relógio distribuído; lease vivo
  não é retomável após restart sem a chave em memória.
- OOPIF/captcha em iframe cross-origin não exercitado; drag HTML5 nativo
  (`Input.setInterceptDrags`) não usado; composição real de IME do SO e touch/pinch em device
  real não testados.
- `verifying` não reusa `challenge::detect`; o fallback `handoff` não é acionado pelo crate.

Backlog P1 detalhado (IDs, aceite, riscos) em [`ROADMAP.md`](ROADMAP.md) §14; segurança em
[`SECURITY.md`](SECURITY.md) §8. Ordem sugerida: latência/coalescência → pixel-crop medido →
desconexão/reconexão → SDK/eventos/webhook → mobile/a11y → integração relay/MCP atrás de flag.

## 14. Links

- [`STREAM-RESEARCH.md`](STREAM-RESEARCH.md) — pesquisa comparativa, medições e ADRs 1–6.
- [`ARCHITECTURE.md`](ARCHITECTURE.md) — decisão §7.2 e posição do crate no motor.
- [`SECURITY.md`](SECURITY.md) — token/audit/B10/escopo e limites.
- [`ROADMAP.md`](ROADMAP.md) — fase 7 (P0 feito em protótipo; P1).
- [`TOOLS.md`](TOOLS.md) §7 — `request_flare` atual (handoff por aba, compatibilidade).
- [`INTEGRATION.md`](INTEGRATION.md) — integração atrás de flag e superfície default intacta.
