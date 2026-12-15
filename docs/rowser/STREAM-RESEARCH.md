# Rowser — Transporte de render/input e HumanControl nativo (nota de pesquisa/decisão)

> Lane de research/design, 2026-12-15. Não toca browser vivo, relay `:19988`, painel, OpenBao nem
> `/root/.local/bin`. Sem medições inventadas: cada número abaixo está marcado como
> **[E]** evidência medida nesta lane, **[C]** constante/limite lido no código, ou **[P]** proposta/
> teoria (estimativa explícita, não benchmark). Fontes no fim.
>
> **Proveniência desta cópia (docs):** nota original em
> `/var/tmp/fefo/ephemeral/rowser-20261215/stream-research.md` (353 linhas, 2026-12-15), copiada
> para o repo em 2026-12-15 pela lane `stream-docs`. O corpo abaixo é o original; o §9 é o
> addendum pós-protótipo. As referências `path:line` foram capturadas no worktree de research
> (base `rowse-phase0` @ `5d70108` + protótipos) e podem andar alguns linhas no commit do
> protótipo: âncoras atuais em `1abf27f` são `browse-page/src/challenge.rs:299` (`detect`),
> `browse-page/src/hitl.rs:165` (`dip_clip`) e `browse-page/src/hitl.rs:381` (`fx/fy`).
> Status do protótipo e contrato de produto: [`HUMAN-CONTROL.md`](HUMAN-CONTROL.md).

## 0. O que já existe (base do comparativo)

| Peça | Estado | Fonte |
|---|---|---|
| Stream do painel | `bridge/rust-forwarder` (**não** é o relay): 1 WS por aba; frames DOWN como **texto** `"<seq>:<base64-jpeg>"`; input UP JSON `tap, pointer, scroll, text, key, nav`; `Page.startScreencast` q80 1600×900; ack CDP imediato + fila `latest-only` de 4 e `drop-not-block`; crop por `Page.captureScreenshot{clip}` a cada **150 ms** | `.../bridge/rust-forwarder/src/main.rs:1-17,182-195,204-206,749,894-920,1008-1036` |
| Auth do stream atual | `X-Stream-Token`/`?t=` = `"<exp>:<hex hmac_sha256(PANEL_SECRET,"stream:<exp>:<tab>")>"`, janela −5 s…+300 s, cache single-use 4096 | idem `:289-341` |
| Input do forwarder | `pointer` down/move/up → `mousePressed/mouseMoved/mouseReleased` com interpolação de ~8 px, ≤12 passos, sleep 8 ms | idem `:1228-1330` |
| Screencast no motor | `browse-cdp` `Page.startScreencast{format:jpeg,quality,everyNthFrame:1}`, ack por frame, fallback `Page.captureScreenshot` quando o Chrome para de pintar (grace 1,5 s, backoff até 1 s, máx 10 fps) | `browse-cdp/src/screencast.rs:19-98` |
| Input no motor | `Input.dispatchMouseEvent` com `button/buttons` bitmask, `force` (pressão) e drag com `Input.setInterceptDrags` + passos | `browse-cdp/src/input.rs:11-32,173-234,236-316` |
| Flank | TZ/locale/UA/viewport via `Emulation.*`; **`deviceScaleFactor:1, mobile:false`**; proxy por `--proxy-server` | `browse-cdp/src/browser.rs:45-61,63-108,501-525` |
| Challenge/HITL no motor | Detectores por vendor + `rect_css`/frame; `hitl start/frame/click/resume`; crop com `dip_clip` que dobra DPR e page zoom; `resume` só libera quando o desafio sumiu | `browse-page/src/challenge.rs:141-233`; `browse-page/src/hitl.rs:163-175,218-296,300-374,380-429,480-534` |
| Flare (crate) | Token `flr1` HMAC single-use, TTL 1–300 s, bind `(raptor_id,tab_id,origin,exp,jti)`; ator por Raptor `Ready/Busy/PausedForHuman/Failed/Closed`; túnel RAII; evento por transição | `rowser-flare/src/token.rs:24-30,45-53`; `rowser-flare/src/pause.rs:28-36,184-238,500-573` |
| Flare (integrado) | `request_flare` = `handoff` por aba (card na página com Continue/Cancel) + token interno cunhado/verificado na mesma chamada, nunca exposto; **sem transporte/stream** | `browse-relay/src/rowse.rs:1314-1400`; `docs/rowser/TOOLS.md:416-463`; `INTEGRATION.md:170-183` |
| Gravação | `recording` no motor: screencast → MJPEG → MKV (sem ffmpeg) ou webm/mp4; canal `sync_channel(30)` com `try_send` e contadores `dropped/coalesced` | `browse-capture/src/recording.rs:19-22,74-84,310`; `browse-capture/src/screencast.rs:24-100` |
| Decisão de arquitetura | Ação humana deve ser **ator nativo** do motor (mesmo render/viewport/input/Flank/context/lease/pausa), "assumir/devolver controle"; transporte é detalhe | `ADDENDUM-browser-x-brand.md:163-180` |

Consequência: o "MJPEG/WS atual" é **um** transporte (texto base64, sem ack de cliente, crop por poll).
O motor já tem as peças de captura/input/gravação, mas **não** tem um canal de controle humano
(ator + lease + transporte) ligado ao relay — é o gap que esta nota resolve.

---

## 1. Comparativo de transporte

### 1.1 Opções

| Dimensão | **A. MJPEG/WS texto (atual)** | **B. WS binário + ack/credit** | **C. JPEG/PNG incremental (tiles/delta)** | **D. WebRTC (VP8/H264/AV1)** |
|---|---|---|---|---|
| Latência de encode | JPEG por frame no Chrome; sem fila de codec **[C]** | idem A **[C]** | idem A + custo de tile/clip **[C]** | encode contínuo no Chrome + jitter buffer/ICE **[P]** |
| Latência de entrega | 1 salto WS; client descarta `seq<=last` **[C]** | 1 salto WS; ack explícito por frame **[P]** | 1 salto WS; N tiles por frame lógico **[P]** | ICE/DTLS/SRTP + NACK/PLI; ~1 RTT de setup + jitter buffer **[P]** |
| Banda | 15 KB/frame sintético 1280×577 q80 a 60 fps = 876 KB/s **[E]** | igual A, com credit para baixar fps/qualidade **[P]** | menor em páginas com muita área estática; maior em movimento total **[P]** | adaptativa por congestão (BWE), tende a menor banda em vídeo, pior em texto fino **[P]** |
| Backpressure | ack é **CDP-side só**; fila 4 + drop local; cliente dropa por `seq` — sem crédito fim-a-fim **[C]** | janela de crédito + ack do cliente; produtor bloqueia/coalesce **[P]** | idem B, por tile **[P]** | nativo (BWE + jitter buffer); sem semântica de "ack de frame" para auditoria **[P]** |
| Crop regional | `captureScreenshot{clip}` one-shot; medido p50 **46 ms** para 320×120 e **58 ms** para 1280×720 **[E]** → poll de 150 ms ≈ 5–7 fps efetivos **[C+E]** | crop no servidor (privacidade) ou no cliente sobre frame cheio (fluidez) **[P]** | tiles só da região; atualização parcial **[P]** | crop exige track separado/renegociação ou crop no cliente **[P]** |
| Multi-Raptor | 1 WS por aba; mux por sessão é possível, mas sem credit por stream → head-of-line **[P]** | 1 WS por lease com credit próprio; opcional mux com credit por stream **[P]** | idem B **[P]** | 1 PeerConnection por lease (custo de ICE/TURN por Raptor) **[P]** |
| Auth | HMAC TTL ≤300 s + cache single-use **[C]** | token de connect TTL curto + ticket rotativo de resume + capability **[P]** | idem B **[P]** | auth no signaling; ICE/DTLS protegem mídia; TURN precisa credencial **[P]** |
| Reconexão | novo attach + novo token; `seq` reinicia por attach **[C]** | ticket rotativo; retoma `seq`/credit sem novo lease **[P]** | idem B **[P]** | renegociação ICE; estado de lease vive fora da mídia **[P]** |
| Gravação/auditoria | gravação existe no motor (MJPEG→MKV) **[C]** | gravação opcional no mesmo sink; auditoria só metadados **[P]** | idem B **[P]** | gravar exige SFU/recorder extra **[P]** |
| Complexidade/ops | baixa; tudo loopback/UDS **[C]** | baixa-média (framing binário + credit) **[P]** | média (tiles, keyframe, dano visual) **[P]** | alta (ICE/TURN, codecs, SDP, testes de rede) **[P]** |
| Testabilidade local | alta (WS + CDP) **[C]** | alta **[P]** | média **[P]** | baixa (precisa harness de rede/NAT) **[P]** |

### 1.2 Medição local desta lane **[E]**

Headless Chrome for Testing **159.0.8154.59**, loopback, perfil temporário, páginas sintéticas
(canvas animado e página de texto), viewport efetivo **1280×577** (janela 1280×720), ack imediato:

| Cenário | Resultado |
|---|---|
| Screencast q80, página animada, 3 s | **180 frames = 60 fps**; média **14,6 KB**/frame (máx 15,3); **876 KB/s**; gap p50 **17 ms**, p95 **24 ms** |
| Screencast q60, mesma página | 59,7 fps; 12,1 KB/frame; 723 KB/s; gap p95 26 ms |
| Screencast q80, página estática, 3 s | **1 frame** em 3 s (screencast é damage-driven); esse frame 124,3 KB |
| `Page.captureScreenshot` clip 320×120 q70 | p50 **46,35 ms**, p95 **52,97 ms**, máx 72,1; 1,7 KB/frame |
| `Page.captureScreenshot` clip 1280×720 q70 | p50 **57,92 ms**, p95 **67,33 ms**, máx 72,34; 14,8 KB/frame |
| `Input.dispatchMouseEvent` (mouseMoved) round-trip | p50 **16,64 ms**, p95 **18,48 ms**, máx 19,78 |

Leituras honestas:
- O screencast sustenta **60 fps** em loopback quando há dano; o gargalo do crop **não é o tamanho**
  (320×120 quase custa o mesmo que 1280×720): é a passada de captura do compositor. Poll de 150 ms
  com captura serial de ~46 ms dá **≤5–7 fps** — ruim para feedback de drag.
- 14,6 KB/frame é **conteúdo sintético de cores planas**; páginas reais com foto/texto devem ficar
  bem acima — **[P]** estimativa 40–120 KB/frame a 1280×720 q70, logo 1,2–3,6 MB/s a 30 fps.
  Não medido; medir com corpus real antes de dimensionar banda móvel.
- O round-trip de input (16,6 ms p50) é folgado para o alvo de 150–250 ms; o orçamento real é
  **RTT de rede + encode + compositor**, não o CDP local.

### 1.3 Recomendação

**B evoluído a partir do A**: WebSocket **binário** com cabeçalho de frame + **ack do cliente +
janela de crédito**, JPEG como codec inicial, keyframe periódico, coalescência `latest-only` por
lease, e **crop no servidor por padrão** (privacidade) com modo "frame cheio + crop no cliente"
quando a fluidez importar mais que o sigilo de pixels. WebRTC só com gatilho medido (§7, ADR-2).

Por quê:
1. **Medido**: A já entrega 60 fps/15 KB por frame em loopback; o que falta é ack/credit e crop
   rápido — não um codec novo. Trocar para WebRTC agora paga ICE/TURN/SDP sem resolver o problema
   real (feedback de drag e privacidade do crop).
2. **Requisito de produto**: crop é fronteira de privacidade (o humano não deve ver a aba inteira);
   `captureScreenshot{clip}` já é a via do motor (`hitl frame`, `browse-page/src/hitl.rs:336-347`),
   mas tem piso de ~46 ms **[E]**; o transporte precisa dos **dois modos**, não de um codec.
3. **Compatibilidade**: mantém protocolo v3/35 tools intactos (`INTEGRATION.md:12-25`) e reusa
   `ScreencastOptions`/`Subscription` (`browse-core/src/driver.rs:864-877`) e o sink de gravação
   (`browse-capture/src/recording.rs`).
4. **WebRTC não dá ack de frame** nem semântica de auditoria; e o alvo p95 ≤150–250 ms local é
   dominado por rede. Fica atrás de `trait Transport` para não fechar a porta.

---

## 2. HumanControl/SessionLease nativo (decisão §7.2)

### 2.1 Posição na arquitetura

```
Raptor (processo/contexto, Flank, lease) ── actor HumanControl (1 por sessão)
   ├─ RenderSurface  (screencast/clip do MESMO TabDriver)  ── Transport (WS binário hoje)
   ├─ InputSink      (Input.dispatch* do MESMO driver; pointer/keys/IME/touch)
   ├─ ChallengeProbe (browse-page::challenge detect/verify)
   ├─ FlareGate      (rowser-flare token + pause state)
   └─ Audit/Events   (metadados; sem pixels/valores)
```

- Um ator por **sessão/Raptor** (não por Pack): `PausedForHuman` já existe como estado por Raptor
  (`rowser-flare/src/pause.rs:28-36,500-573`) e o teste de 3 Raptors prova irmãos seguindo
  (`ARCHITECTURE.md:207-224`). O `HumanControl` **é** esse ator estendido, não um canal paralelo.
- Mesmo pipeline: o stream lê o `TabDriver` do Raptor (o mesmo que `click`/`screenshot` usam);
  input entra pelo `InputSink` do mesmo driver (`browse-cdp/src/input.rs`); Flank/contexto/lease
  não mudam; a pausa é a do Flare (não derruba estado, `ADDENDUM:167-177`).
- Superfície pública: **"assumir controle"/"devolver controle"** (`take_over`/`release`), nunca
  "stream de vídeo". Transporte é detalhe interno (`ADDENDUM:171-174`).

### 2.2 Estados observáveis

```
running ──challenge_detected──► paused (handoff_requested)
   ▲                                   │ take_over
   │                                   ▼
   │                              human_active ──release/confirm──► verifying
   │                                   │                              │
   └──────────── resumed ◄─────────────┴────────── ok ───────────────┘
                                        │ falha/timeout
                                        ▼
                                 failed | expired   (fallback: handoff atual)
```

- `challenge_detected` vem de `challenge::detect` (`browse-page/src/challenge.rs:141-233,300-338`);
  `verifying` reusa `challenge::detect(Duration::ZERO)` e a regra `cleared` do `hitl resume`
  (`hitl.rs:480-534`).
- Eventos por transição (`handoff.state`) com `lease_id, raptor_id, tab, origin, challenge.kind,
  state, at, reason` — sem pixels, sem valores, sem token (padrão `FlareEvent`, `pause.rs:184-238`).
- Timeouts configuráveis: `request_ttl` (default 120 s, faixa 30–900), `token_ttl` (default 60 s,
  máx 300 s — `token.rs:24-30`), `human_idle` (default 180 s), `verifying` (default 10 s),
  `hard_cap` (default 600 s — igual `request_flare`, `rowse.rs:1358-1366`).
- Retomada: automática quando `verifying` dá `cleared`; confirmação explícita do operador opcional
  (`release{confirm:"resume"}`) para fluxos sensíveis (2FA/pagamento). Timeout → `expired` +
  fallback `handoff` atual; cancelamento → `failed` (sem derrubar irmãos).
- Enquanto o humano age, o **agente não trava**: a chamada do agente recebe `handoff_requested`
  e segue com `await_state`/poll de evento; outros Raptors e o próprio Raptor (fora da aba em
  handoff) continuam, como já ocorre no `handoff` por aba (`rowse.rs:1390-1399`).

### 2.3 API (interna e produto)

- Interna: `HumanControl::request(lease)`, `take_over(lease, token)`, `release(lease, outcome)`,
  `state(lease)`; `SessionLease` carrega `raptor_id`, `tab_id`, `origin`, `owner`, `fencing`
  (lease/fencing já existe por aba, `SECURITY.md:29-35`).
- MCP: `request_flare` continua (compat, `TOOLS.md:416-463`); nova tool atrás de flag
  `human_control {action: request|take_over|release|status, tab|raptor_id, ttl_s}`.
- SDK/browser: `browser.handoff.request()`, `.takeOver()`, `.release()`, `on("handoff.state")`.

---

## 3. Input completo e coordenadas

### 3.1 Eventos

| Entrada | Mapeamento | Observação |
|---|---|---|
| pointer down/move/up | `mousePressed/mouseMoved/mouseReleased` com `button` + `buttons` bitmask (1/2/4/8/16) e `clickCount` | `input.rs:11-32,188-223`; `force` 0.5 pressionado / 0 solto evita tell de evento sintético (`:184-186,202-204,220-221`) |
| drag | down → move interpolado (~8–16 ms por passo; ≥1 passo por segmento) → up; `Input.setInterceptDrags` quando o alvo é HTML5 drag | forwarder: ~8 px/≤12 passos/8 ms (`main.rs:182-195,1228-1262`); motor: passos explícitos (`input.rs:236-316`) |
| coalescência | cliente envia no máximo 1 move a cada ~8–16 ms e mantém o último ponto; servidor aplica o último por janela | **[P]**; hoje o painel manda ~30–60 ms e o forwarder interpola (`CONTRACT.md:1-20`) |
| wheel | `mouseWheel` com `deltaX/deltaY` e ponto do cursor | `input.rs:224-231`; forwarder `main.rs:1291-1300` |
| teclado | `keyDown/keyUp/rawKeyDown` com VK Windows, `code`, `text`/`unmodifiedText`, `location`, `autoRepeat`, `isKeypad`; comandos mac (`selectAll/copy/undo/...`) | `input.rs:34-161` |
| IME/composição | `Input.imeSetComposition` para pré-edição e `Input.insertText` no commit; **não** ecoar o buffer de composição em evento/log | **[P]** (hoje só `insertText`, `main.rs:1302-1312`); composição precisa de `compositionstart/update/end` |
| touch/pinch | `Input.dispatchTouchEvent` (`touchStart/Move/End`) + dois pontos para pinch; fallback pointer para mouse | **[P]**; não existe no forwarder atual |
| foco | `Page.bringToFront` no attach (feito, `main.rs:970`) e re-foco antes de teclado; `Emulation.setFocusEmulationEnabled` para headless | **[P]** parcial |

### 3.2 Cadeia de coordenadas (uma única verdade)

```
rect do cliente (CSS px na tela do humano)
  → crop (x,y,w,h do lease, CSS px)            [servidor]
  → viewport CSS px (layout viewport do Chrome)
  → DIP clip (dpr × pageZoom dobrados; scale = 1/(dpr·zoom))   [hitl.rs:163-175]
  → Input.dispatchMouseEvent{x,y} em CSS px do viewport        [input.rs:173-234]
```

- `hitl` já prova a dobra de DPR/zoom: `dip_clip` + `scale` + `width/height` reportados
  (`hitl.rs:336-360`) e o teste `dip_conversion_folds_dpr_and_page_zoom` (`:561-579`).
- Flank aplica `deviceScaleFactor:1, mobile:false` (`browser.rs:511-520`): com DPR forçado a 1 a
  cadeia é identidade, mas **se o Flank ganhar DPR > 1** o `dip_clip` continua correto (ele usa o
  DPR do viewport, não o do Flank). Regra: o cliente **nunca** calcula DPR; manda fração 0..1 do
  crop e o servidor resolve (`crop_tap_to_page`, `main.rs:252-261`; `hitl click` usa `fx/fy`,
  `hitl.rs:380-419`).
- Zoom/fullscreen no cliente = transformação de view apenas; o ponto enviado é sempre normalizado
  ao crop. Fora de 0..1 → recusa, nunca clamp silencioso (`main.rs:254-257`).
- Sliders: hCaptcha/reCAPTCHA/Turnstile usam arrasto contínuo no handle (alguns com "press & hold"
  do PerimeterX, `challenge.rs:157`); Arkose/FunCaptcha varia (imagem/áudio). Regra: down no
  elemento, ≥N moves com espaçamento 8–16 ms, velocidade não constante, up **no** alvo; sem
  teleporte (1 move gigante = falha). Não há benchmark de "passa no captcha" — validar com slider
  sintético e, no produto, com o operador (§6).

---

## 4. Segurança, escopo e capability

| Requisito | Desenho |
|---|---|
| Token de conexão | single-use, TTL curto (30–60 s), HMAC domain-separated `flr1` com bind `(lease_id, raptor_id, tab_id, origin, challenge, capability, exp, jti)` — extensão do `FlareBind` atual (`token.rs:45-53,157-181`) |
| Capability | header `X-Handoff-Capability` (HMAC) com escopo `take_over`/`input`/`frame`; mint no painel/relay, replay cache no verificador (mesmo padrão do capability v1, `SECURITY.md:19-27`) |
| Reconexão | `session_ticket` rotativo (não o token de connect) assinado no mesmo keyring; aceita 1 reconexão por rotação; ticket antigo morre no uso (evita replay após queda) **[P]** |
| Revogação | `release`/timeout/`destroy_raptor` fecham o túnel na hora (RAII `Tunnel`, `pause.rs:90-115,553`) e revogam o lease; frame/input em voo são descartados por `seq`/lease |
| Rate-limit | por lease: máx 120 msg/s de input, 60 fps de frame, 10 tentativas de connect/min; excesso = close 4408 sem detalhe |
| Escopo | lease é por **Raptor/aba/origem**; nada de perfil inteiro; origem comparada byte-a-byte (`token.rs:261-263`) |
| Sem segredos no stream/log | frames são pixels (não DOM); nunca serializar cookies/tokens/URLs com credencial; registry anti-egresso e scrub continuam (`SECURITY.md:36-56`); `password` revelado bloqueia captura (B10, `SECURITY.md:50-56`) |
| Campos mascarados | `type=password` renderiza dots por padrão; com "mostrar senha" ligado o B10 recusa screenshot/recording/stream (`hitl.rs:300-301`); IME buffer nunca ecoado |
| Auditoria | 1 linha JSON por lease: `ts, lease_id, raptor_id, tab, origin, challenge_vendor/kind, state, outcome, quem (session/operator id), ttl, bytes_frames, dropped, latency_ms_p50/p95` — **sem** pixels, valores, tokens, códigos |
| Gravação | off por padrão; opt-in reusa `browse-capture` (MJPEG→MKV/webm), com `dropped/coalesced` e retenção declarada; nunca grava campo revelado |
| Fallback | se o transporte/lease falhar: card `handoff` atual por aba (`handoff_card.rs`) — mesmo outcome `resumed/timeout/cancelled` (`rowse.rs:1314-1322`) |
| Notificação | webhook assinado (HMAC) `handoff.requested`/`handoff.resolved` com metadados; Telegram/painel como canais, sem conteúdo |

---

## 5. Contrato versionado v1

### 5.1 Tipos de challenge (enum fechado, extensível por versão)

`cloudflare` (`turnstile|interstitial|block`), `hcaptcha`, `recaptcha` (`v2|v3|enterprise`),
`arkose` (FunCaptcha), `perimeterx` (`press_hold`), `datadome`, `akamai`, `imperva`, `aws-waf`,
`generic`; `kind ∈ {interactive, non-interactive, block}`. Base real: `challenge.rs:141-233`
(arkose **não** detectado hoje — item P1).

### 5.2 REST/WS resumido

```jsonc
// POST /v1/handoff   (capability: handoff:request)
{ "raptor_id": "r-7f3a", "tab": 12, "origin": "https://example.com",
  "reason": "captcha|2fa|consent|manual",
  "challenge": { "vendor": "hcaptcha", "kind": "interactive",
                 "selector": ".h-captcha iframe", "rect_css": {"x":40,"y":300,"width":320,"height":120} },
  "ttl_s": 120, "view": "crop|full" }
// 201
{ "lease_id": "hl-1", "token": "…", "ws": "wss://…/v1/handoff/ws?lease=hl-1",
  "expires_at": "…", "view": {"mode":"crop","rect_css":{…}}, "state": "handoff_requested" }
```

```text
WS binário (frame):  magic u8=1 | flags u8 (keyframe|crop|full) | seq u32 | ts_ms u32
                     | x u16 | y u16 | w u16 | h u16 | jpeg…
WS texto (controle): {"type":"ack","seq":N,"credit":K}
                     {"type":"input","ev":"pointer|key|wheel|touch|ime", …}
                     {"type":"state","state":"human_active","at":"…"}
                     {"type":"crop","rect":{…}}  {"type":"full"}  {"type":"release","outcome":"resume"}
```

- `ack` avança a janela (crédito): sem ack, o produtor coalesce para o último frame e para de
  emitir ao esgotar o crédito (`drop-not-block`, como a fila 4 do forwarder, `main.rs:749,903-909`).
- Eventos de estado (também via SSE/webhook): `handoff.state` com os campos do §2.2.
- Erros: `4401` token inválido, `4403` escopo/capability (ou `reason:"revoked"` em revogação
  imediata), `4404` lease inexistente, `4408` rate-limit, `4409` lease expirado, `4410`
  substituído por outro operador; corpo `{code, message, retryable}` sem detalhe interno. Humano
  desconectou sem release → `verifying`/`expired` com `reason:"disconnected"` e fallback card,
  nunca lease órfão.
- SDK: `browser.handoff.request()/takeOver()/release()/on("handoff.state")`; CLI
  `rowser handoff request|status|release --raptor …`; MCP `human_control` (§2.3).
- Versionamento: `v1` no path e `contract:1` nos eventos; campos novos opcionais; enum de vendor
  cresce sem quebrar (desconhecido → `generic`).

### 5.3 UX/estados visuais

`running` (nada visível) → `challenge_detected` (badge "desafio detectado") →
`handoff_requested` (card "Rowser precisa de você" + botão **Assumir controle**) →
`human_active` (banner fixo **"Você está no controle"**, borda de foco, botão **Devolver
controle**, ESC = devolver) → `verifying` ("verificando…", spinner não bloqueante) →
`resumed` ("Controle devolvido ao agente") | `expired`/`failed` ("Sessão expirada — o agente
segue com handoff padrão"). Acessibilidade: foco visível, contraste ≥4.5:1, `aria-live="polite"`
para transições, atalhos (Tab/Enter/ESC), leitor de tela recebe estado + instrução (não pixels),
respeito a `prefers-reduced-motion`; mobile: toque/pinça, botão de liberar sempre alcançável,
sem depender de hover.

---

## 6. Plano de qualidade

| Frente | Teste | Critério |
|---|---|---|
| Slider sintético hCaptcha | página fixture com slider + verificação de caminho (`pointerdown`, ≥20 `pointermove` a 8–16 ms, `pointerup` no alvo) | evento `input` no handle, posição final ±2 px, sem teleporte (maior salto ≤ 24 px), `resumed` |
| Caos de rede | proxy local com latência/jitter/perda; derrubar WS no meio do drag | reconexão com ticket rotativo, `seq`/credit retomados, nenhum frame duplicado, lease único |
| Backpressure | cliente lento que não acka; 2 min de animação | memória limitada, frames coalescidos, contador `dropped` > 0, input nunca bloqueado por frame |
| Concorrência | 8 Raptors, 2 operadores, 2 leases simultâneos | cada lease só vê seu crop; irmãos completam; sem vazamento de estado entre leases |
| Token/escopo | single-use, expirado, Raptor/tab/origem errados, revogado, replay | 4401/4403/4409; token errado não gasta `jti` (padrão `token.rs:255-265`) |
| Vazamento | scan de logs/eventos/frames; clipboard/paste; senha revelada | 0 ocorrências de valor/token/cookie; B10 recusa captura; clipboard do host não é espelhado |
| Latência | input→paint medido no cliente, p50/p95 | **p95 ≤150–250 ms em rede local** (alvo do ADDENDUM:145-147); hoje input loopback p50 16,6 ms **[E]**, folga para RTT |
| Regressão | 35 tools/v3 default intactos | paridade byte-a-byte da superfície sem flag (`INTEGRATION.md:12-25,198-211`) |

Riscos/limites: (a) piso de captura **~46 ms** por `captureScreenshot` **[E]** limita crop a
~15–20 fps mesmo com pipeline; medir pipelining concorrente antes de prometer fluidez em crop;
(b) páginas reais pesam mais que o fixture — medir corpus; (c) `Page.startScreencast` no modo
headless pode variar por versão do Chrome (pinar 159, `ROADMAP.md:205`); (d) OOPIF/iframe de
captcha: detector e clique já cobrem iframe filho (`challenge.rs:260-293`), mas frame sintético
de captcha pode ficar fora do AX/screenshot principal; (e) IME/touch não existem hoje — são
trabalho novo, não flag; (f) acessibilidade de um canvas de pixels exige UI DOM paralela.

### Fases

- **P0 (protótipo mínimo validável, atrás de flag, sem deploy)**: WS binário + ack/credit + crop
  por `captureScreenshot{clip}` + pointer/keys + lease/token single-use + estados + E2E do slider
  sintético + `handoff` fallback. Aceite: p95 local ≤250 ms, drag contínuo, irmãos seguem,
  zero segredo em log.
- **P1 (produto)**: reconexão rotativa, webhook/notificação, mobile/touch/pinch, IME/composição,
  acessibilidade, gravação opt-in, multi-operador, métricas, detecção `arkose`, e decisão
  WebRTC **só** com medição que reprove o P0 (ADR-2). Nada disso toca relay vivo até o gate.

---

## 7. Decisões registradas (ADRs curtas)

- **ADR-1 — Ação humana é ator nativo (decisão do operador, 2026-12-15, ADDENDUM §7.2).**
  `HumanControl`/`SessionLease` dentro do motor (browse-core/browse-cdp/rowser), mesmo pipeline
  render/viewport/input/Flank/contexto/lease/pausa Flare; UX/API fala "assumir/devolver controle";
  transporte é detalhe. `captcha-drag` do mirror-forwarder é **só ponte temporária** até o P0.
- **ADR-2 — Transporte v1 = WS binário JPEG + ack/credit; WebRTC adiado com gatilho.**
  Adotar B (§1.3). Reavaliar WebRTC apenas se (i) p95 medido em rede real > 250 ms com B, ou
  (ii) banda móvel > orçamento com corpus real, ou (iii) requisito de vídeo contínuo. `trait
  Transport` mantém a porta aberta; sem codec/ICE no P0.
- **ADR-3 — Token/lease.** Token de connect single-use TTL 30–60 s (máx 300 s, padrão
  `rowser-flare`), bind `(lease, raptor, tab, origin, challenge, capability)`, ticket rotativo de
  reconexão, revogação imediata, auditoria só metadados. Reusa `FlareIssuer/Verifier`, não inventa
  cripto nova.
- **ADR-4 — Estados e retomada.** `running → challenge_detected → paused/handoff_requested →
  human_active → verifying → resumed | failed/expired`; `verifying` automático com
  `challenge::detect`, confirmação opcional para fluxos sensíveis; timeout → fallback card;
  irmãos nunca pausam.
- **ADR-5 — Crop é fronteira de privacidade e de fluidez.** Default `view=crop` (clip no servidor,
  ~15–20 fps medido); `view=full` (screencast 60 fps medido, crop no cliente) só com lease
  explícito e B10 ligado. Nunca transmitir aba inteira por padrão.
- **ADR-6 — Gravação/auditoria.** Auditoria = metadados por lease (início/fim/outcome/quem/
  quando/qual Raptor/qual origin), sem pixels nem valores; gravação opt-in reusa
  `browse-capture` (MJPEG→MKV), com retenção e scrub declarados; nunca grava campo revelado.

---

## 8. Fontes

- `ADDENDUM-browser-x-brand.md:108-180` (§7, 7.1, 7.2) — fonte obrigatória.
- `docs/rowser/ARCHITECTURE.md:22-32,71,88-100,182-186,226-246`; `SECURITY.md:19-35,36-56,61-65,84-98,100-140`;
  `TOOLS.md:33-53,416-463`; `INTEGRATION.md:10-25,79-122,140-183,198-211,252-263`; `ROADMAP.md:54-70,103-114,189-199,205`.
- Código: `browse-cdp/src/{screencast.rs,input.rs,browser.rs}`; `browse-core/src/driver.rs:864-877`;
  `browse-page/src/{hitl.rs,challenge.rs}`; `browse-relay/src/rowse.rs:1311-1400`; `rowse.rs` tools;
  `rowser-flare/src/{token.rs,pause.rs}`; `browse-capture/src/{screencast.rs,recording.rs}`;
  `browse-relay/src/handoff_card.rs`.
- Forwarder atual: `ephemeral-opencode/bridge/rust-forwarder/src/main.rs` (linhas citadas acima).
- Medição local **[E]**: `/tmp/opencode/rowser-stream-research/measure.mjs` (Chrome for Testing
  159.0.8154.59, loopback, perfil temporário, páginas sintéticas; 2026-12-15).
- Protótipos: `/tmp/opencode/rowser-phase1` (contexto/proxy) @ `680b95d`;
  `/tmp/opencode/rowser-flare` (fase 4, token/ator) @ `15fed49`;
  `/tmp/opencode/rowser-totp` (fase 5, `rowser-vault`) @ `52631ed`. Os nomes
  `rowser-phase4`/`rowser-phase5-totp` **não existem** no disco.
- Estado do paliativo: `ephemeral-opencode` @ `424bc56` (`feat(browser): drag on the stream`),
  árvore limpa, **não deployado**; contrato em `rowser-20261215/captcha-drag/CONTRACT.md`.

## 9. Addendum pós-protótipo (2026-12-15, lane `stream-docs`)

O P0 desenhado no §6 foi construído na lane `stream-proto` e fechado em **`1abf27f`**
(branch `rowser-stream`, crate `rust/crates/rowser-stream`; base `c523906`). O que mudou em
relação ao plano, com evidência:

- **Feito:** estados + `HumanControl`/`SessionLease`; token `rstr1` single-use/TTL/scope com
  ticket rotativo; WS binário com `ack`/janela e hub latest-only; input completo (pointer/drag
  interpolado, wheel, teclado/texto, IME, touch/pinch, foco); mapeamento crop→CSS→DPR;
  `GatedTab`; audit só metadados; E2E com slider sintético e **2 Raptors headless reais**.
- **Medido:** 12 unit + 4 `human_control` + 1 `e2e_slider`; clippy 0; primeiro frame ≈ 44 ms;
  drag A com 25 moves/span ≈ 419 ms; **p95 = 337,2 ms** — o alvo de produto ≤ 150–250 ms
  **não** foi atingido no P0 (dominado por `pointerup` aguardando a fila de interpolação).
- **Ainda fora:** pixel-crop server-side (P0 manda frame do viewport cheio; crop é metadata),
  WebRTC/QUIC, gravação/replay, SDK/CLI/webhook/notificação, UI/mobile/a11y, B10/mascaramento de
  pixel, integração relay/MCP e arbitragem multi-operador. Detalhe e backlog em
  [`HUMAN-CONTROL.md`](HUMAN-CONTROL.md) §13 e [`ROADMAP.md`](ROADMAP.md) §14.
- **Correção de estado:** o §8 registra o `captcha-drag` como "não deployado" (verdade no
  momento da research). O estado medido em 2026-12-15 registra o deploy do `browser-stream`
  (`19f46ab6`) e do `opencode-thin-api` (`67f56310`) como **ponte temporária**; a engine nativa
  segue sem deploy.
- **Supersedido (merge final @ `3cc43c1`):** a evolução P1 (`86833c0`) e a integração
  (`659309c`) fecharam o p95 (assert ≤250 ms, medido 54–71 ms), o pixel-crop server-side,
  a graça de desconexão/multi-operador, o webhook/CLI e a tool `human_control` atrás da
  flag no relay. Permanecem fora: WebRTC/QUIC (só com gatilho), gravação/replay,
  UI/mobile/a11y completa, B10 wired, gate `protocol_send` no dispatch do relay e
  durabilidade de token/lease. O texto acima fica como retrato datado do P0.
