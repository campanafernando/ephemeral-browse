# Rowser — Superfície MCP e taxonomia Swarm

> Fase 0: **zero mudança na superfície MCP**. O servidor continua registrado como `browse` no
> `opencode.json`; nomes, schemas, descrições, instructions e skill (`skill://browse/SKILL.md`) são
> os mesmos de `5d70108`. Os 9 nomes-alvo de [`TOOLS.md`](TOOLS.md) são contrato de evolução, não
> tools registradas ainda.
>
> **Exceção opt-in (integração):** com `OPENCODE_BROWSER_ROWSER_TOOLS=1` /
> `ROWSER_TOOLS=1` no processo do relay, 11 tools Rowser entram na superfície
> (10 do relay, incluindo `hunt` e `human_control`, + `vault_totp` da página; ver §5 e
> [`INTEGRATION.md`](INTEGRATION.md)).
> **Flag OFF (default): nada muda —
> 35 tools MCP com Labs off / 36 registradas, como abaixo.**
>
> **Atualização Fase 6 (2026-12-15, Wave 1 @ `b6398f3`):** nenhuma tool nova —
> `rowser-engine`/`engine/**` não registram nada no relay/MCP (fronteira de
> biblioteca + scaffold standalone). Contagens **inalteradas por construção:
> OFF 35/36 e ON 46/47** (Labs off/on); a re-medição é do gate final da fase.
> Ver [`P6-ENGINE.md`](P6-ENGINE.md).
>
> **Atualização Fase 3 (2026-12-15):** nenhuma tool nova nas lanes P3-08..P3-11. A tool
> `screenshot` ganhou só o param booleano `som` (default `false`; overlay numerado + mapa,
> B10 antes da captura — [`SOM.md`](SOM.md)) e `ax_snapshot` manteve o `outputSchema` (descreve
> só `mode:"ax"`; `compact`/`aria` são texto). Contagens **inalteradas e medidas**: OFF
> 35/36 e ON 46/47 (Labs off/on) via `tools/list` real (LA-P0-04).

## 1. Superfícies

| Superfície | Quem recebe | Tools |
|---|---|---|
| `all` | CLI/health check; cliente que pede `--tools all` | todas (35 MCP com Labs off; 36 com `pdf` Labs ligado) |
| `plain` | OpenCode (default) | todas menos `execute` (34 com Labs off) |
| `execute` | demais clientes MCP | `execute`, `status`, `tabs`, `lease`, `job_status`, `job_cancel` |

`OPENCODE_BROWSER_TOOLS=plain|execute|all` no relay sobrescreve; `browse mcp --tools <...>` (e
`rowser mcp serve --tools <...>`) pede a superfície por conexão. A chave do server e o namespace
`tools.browse.*` ficam inalterados na Fase 0 (renomear é corte coordenado pós-swap).

## 2. As 35 tools atuais (Labs off) — autoria Swarm

Total registrado 36 (35 com Labs off). `pdf` é Labs.

| # | Tool | Crate / classe | Autoria Swarm (hoje) | Garantia/observação |
|---|---|---|---|---|
| 1 | `status` | relay (sessão) | Pack (observabilidade) | Relay/extensão/abas/updates; sem segredo. |
| 2 | `tabs` | relay (sessão) | Pack / Raptor (aba) | Abre/fecha/lisa abas; `new` ainda é aba no perfil único. |
| 3 | `handoff` | relay (sessão) | Flare (parcial) | Pausa por aba; humano clica Continue; pausa só aquele tab. |
| 4 | `demonstrate` | relay (sessão) | Flare (parcial) | Grava passos para o operador; redige só `type=password` (gap conhecido). |
| 5 | `settings` | relay (sessão) | Pack | Configurações/allowlist/read-only/labs. |
| 6 | `lease` | relay (sessão) | Pack (coordenação) | Lease por tab + fencing; enforcement opt-in (`OPENCODE_BROWSER_LEASE_ENFORCE=write|all`). |
| 7 | `navigate` | page | Raptor (navegação) | Já é nome-alvo; allowlist/readOnly/group; origem https. |
| 8 | `snapshot` | page (percepção) | Raptor (percepção) | Snapshot compacto DOM/aria com refs `eN`; base do futuro `ax_snapshot`. |
| 9 | `click` | page (ação) | Raptor (Flank/Raptor action) | Ação por ref/selector/coords. |
| 10 | `fill` | page (ação) | Raptor | Preenche campos; **não** usar para segredo. |
| 11 | `fill_secret` | page (segredo) | Vault (Fase 5) / Raptor | Ref `vault://`; capability HMAC v1; resultado `[hidden: N characters]`. |
| 12 | `type` | page (ação) | Raptor | Digitação em elemento focado. |
| 13 | `press` | page (ação) | Raptor | Teclas. |
| 14 | `select` | page (ação) | Raptor | Select options. |
| 15 | `hover` | page (ação) | Raptor | Hover. |
| 16 | `drag` | page (ação) | Raptor | Drag & drop. |
| 17 | `scroll` | page (ação) | Raptor | Scroll. |
| 18 | `eval` | page (ação) | Raptor | Eval 2 worlds; recusado com segredo preenchido na aba. |
| 19 | `wait_for` | page (percepção) | Raptor | Espera condição. |
| 20 | `dialog` | page (ação) | Raptor | Aceita/descarta diálogos. |
| 21 | `upload` | page (ação) | Raptor | Upload de arquivos por roots permitidos. |
| 22 | `emulate` | page (Flank parcial) | Flank (viewport/UA/geo/offline) | Timezone/locale recusados pela extensão; sem proxy. |
| 23 | `webmcp` | page | Raptor | WebMCP; recusado com segredo na aba. |
| 24 | `hitl` | page (Flare parcial) | Flare | Sessão HITL por tab (`start/frame/click/status/resume`), rect/crop. |
| 25 | `screenshot` | capture | Raptor (captura) | Guarda de senha revelada (B10); scrubbing; param `som` (default false, P3-08) desenha overlay numerado + mapa, só viewport PNG. |
| 26 | `screenshot_diff` | capture | Raptor (captura) | Diff pixel; guarda B10. |
| 27 | `pdf` | capture (Labs) | Raptor (captura) | Labs, off por default; recusado com segredo na aba. |
| 28 | `network` | capture (rede) | Raptor (rede) | Captura/stop; stop semeia redaction do registry. |
| 29 | `console` | capture (rede) | Raptor | Read recusado com segredo na aba; scrubbed. |
| 30 | `recording` | capture | Raptor (captura) | MJPEG/MKV; guarda B10; sem ffmpeg obrigatório. |
| 31 | `extract` | capture (scrape) | Raptor (percepção) | CSS/XPath/JSON-LD; `world:"main"` recusado com segredo. |
| 32 | `network_har` | capture (rede) | Raptor (rede) | HAR 1.2 redigido (scrub por registry). |
| 33 | `download` | capture (scrape) | Raptor | Same-origin, roots, sha256. |
| 34 | `job_status` | capture (jobs) | Pack (telemetria) | Status de scrape job. |
| 35 | `job_cancel` | capture (jobs) | Pack (telemetria) | Cancelamento cooperativo. |
| 36* | `execute` | script | Hunt (embrião) | JS QuickJS estilo Playwright; `Promise.all` até 16 em voo; **não** é MCP surface plain. |

\* 35 MCP com Labs off = as 35 linhas sem `pdf`; `execute` entra conforme superfície.

## 3. Mapa Swarm × tools atuais (honesto)

| Primitivo | Correspondência hoje | Veredicto |
|---|---|---|
| **Pack** | `browse-relay` + binário `rowser`: relay HTTP/WS, registry de abas, settings, lease, jobs | Embrião; faltam fila/scheduler/gRPC/UDS e `Pack` como crate novo. |
| **Raptor** | `tabs new`/`navigate` (aba no perfil) ou processo Firefox com perfil dedicado | Alias de aba; Raptor isolado (`BrowserContext`) é Fase 1. |
| **Hunt** | `execute` com `Promise.all` (≤16 em voo) + `lease` | Padrão de script; barreira/telemetria/`hunt` é Fase 1. |
| **Flank** | `emulate` (viewport/UA/geolocation/offline) + perfil Firefox | Parcial; proxy/timezone/locale/coerência são Fase 1. |
| **Imprint** | nada (registry só guarda ids de aba) | Fase 2. |
| **Flare** | `handoff` por aba + `hitl` + `demonstrate` + stream com token single-use | Parcial 1:1 conceitual; pausa por Raptor/WebRTC é Fase 4. |
| **Perception / AX** | `snapshot` DOM/aria | `ax_snapshot` com AXTree/bounds é Fase 3. |
| **Vault** | `fill_secret` + capability + lease | `rowser-vault` + TOTP/OTP é Fase 5. |

## 4. Mapeamento 1:1 para as 9 tools-alvo

Detalhes de args/retornos/erros/garantias/exemplos em [`TOOLS.md`](TOOLS.md).

| Tool alvo | Tool atual | Status |
|---|---|---|
| `spawn_raptor` | `tabs new` + `navigate` (sem isolamento) | implementado atrás de flag (processo isolado) — ver §5 |
| `hunt` | `rowser-pack`/`rowser-raptor` atrás da flag | implementado atrás de flag (P1-09; v1 sem `steps`/JS) — ver §5 |
| `navigate` | `navigate` | direto (nome já igual); opera também em aba Raptor |
| `ax_snapshot` | `snapshot` (DOM/aria) | implementado atrás de flag (`compact`/`aria`/`ax`) |
| `act` | `click`/`fill`/`type`/`press`/`select`/`hover`/`drag`/`scroll`/`dialog`/`upload` | implementado atrás de flag por `ref`/backendNodeId (P3-07) — ver §5 |
| `vault_fill` | `fill_secret` | implementado atrás de flag como alias que delega a `fill_secret` |
| `request_flare` | `handoff` + `hitl` | implementado atrás de flag via `handoff` atual |
| `imprint_save` | — | implementado atrás de flag, parcial (crate `rowser-imprint`; disco 0600 só com env key; IndexedDB `PartialCapture` explícito) |
| `imprint_clone` | — | implementado atrás de flag, parcial (idem; clone isolado com escopo/caps antes de spawnar) |

Regra: aliases só entram na superfície MCP quando forem semanticamente verdadeiros (não expor
`spawn_raptor` como `tabs new`). Nomes antigos ficam preservados (alias/dual-name) durante a
migração de prompts/automações.

## 5. Superfície Rowser opt-in (flag)

§3 descreve a Fase 0; esta seção é o estado integrado atual. Fonte completa:
[`INTEGRATION.md`](INTEGRATION.md).

Com `OPENCODE_BROWSER_ROWSER_TOOLS=1` ou `ROWSER_TOOLS=1` truthy no processo
que monta as tools, `browse_relay::tools()` anexa 10 tools às 6 do relay (16) e
`browse::relay::local_tools()` anexa `vault_totp` da página: 11 tools Rowser
(relay 16, página 18+1=19, capture 11, `execute` 1; total registrado 47;
46 com Labs off). **Contagens medidas via `tools/list` real** (LA-P0-04, `c00ac0f`):
MCP stdio `--tools all` + extensão fake: OFF 35/36, ON 46/47 Labs off/on — bate com
a derivação; superfície `plain` do OpenCode tem menos (`execute` fora), não medida).
**Flag OFF
(default): superfície intacta — 6 tools do relay, 35 MCP com Labs off / 36
registradas.**

| Tool nova | O que faz | Superfícies |
|---|---|---|
| `spawn_raptor` | Processo Chromium headless isolado (Raptor) + primeira aba; `flank.proxyRef` opcional (`vault://…`, resolver+binding `https://proxy.invalid`, sem credencial inline) | `plain`, `all` |
| `destroy_raptor` | Encerra o Raptor (abas + processo) — novo, fora das 9 originais | `plain`, `all` |
| `ax_snapshot` | Árvore AX via CDP (`compact`/`aria`/`ax`), sem valores de campo | `plain`, `all` |
| `act` | Ação por `ref` AX/`backendNodeId` (sem CSS/JS/`secret_ref`); recheck anti-TOCTOU; texto nunca ecoado | `plain`, `all` |
| `hunt` | Onda paralela (1..8 tasks) de Raptors isolados via `rowser-pack`: valida antes de spawnar, sem `eval`/JS/`steps`; cada task abre a `url`, reporta url/title e destrói o Raptor; parciais `ok:false`, `failFast`/timeout com cleanup | `plain`, `all` |
| `imprint_save` | Snapshot cifrado (cookies + storage) em disco 0600 só com env key (senão memória); IndexedDB parcial explícito | `plain`, `all` |
| `imprint_clone` | Clona imprint em Raptors novos isolados (escopo/caps validados antes de spawnar) | `plain`, `all` |
| `request_flare` | Pausa humana por aba via `handoff` atual, outcome `resumed`/`timeout`/`cancelled` | `plain`, `all` |
| `human_control` | Takeover nativo de uma aba Raptor (`rowser-stream`): lease pausado, WS loopback, metadata sem token (entrega out-of-band) | `plain`, `all` |
| `vault_fill` | Alias que delega a `fill_secret` (mesmos args/saída) | `plain`, `all` |
| `vault_totp` | Código TOTP RFC 6238 (6/30/SHA-1) de seed base32, com os mesmos args/guardas de `fill_secret`; saída `[hidden: 6 characters]` | `plain`, `all` |
| `navigate` (existente) | Opera na aba Raptor retornada por `spawn_raptor` como nas demais abas | já existia |

**`outputSchema` (LA-P0-01, `c00ac0f`):** `ax_snapshot` descreve o objeto JSON de
`mode:"ax"` (`compact`/`aria` são texto puro, sem `structuredContent`, sem virar erro);
`vault_fill` espelha o schema de `fill_secret`; `human_control` tem schema único e
frouxo (sem `required`, token nunca tem campo). **Pós-p4-core (`00ddb3e`):** em
`take_over` de lease `Paused` com capability expirada o output metadata ganha
`view:"renewed"` e `token_renewed:true`; o schema segue frouxo e **nenhuma tool nova**
entra — contagens OFF 35/36 e ON 46/47 intactas. Erro de tool é sempre resultado
`isError:true`; só erros de protocolo (parse `-32700`, método `-32601`, resource
`-32602`) são erros JSON-RPC (LA-P0-02 auditado, teste `mcp_protocol`).

Superfícies (`surface.rs`): `plain` = tudo menos `execute`; `all` = tudo;
`execute` = lista fixa (`execute, status, tabs, lease, job_status,
job_cancel`) — os nomes Rowser **não** aparecem listados nela. A tool `hunt`
(P1-09) está registrada atrás da flag (`plain`/`all`): args
`tasks/concurrency/mode/timeoutSeconds/barrier/flank`, validação completa antes
de spawnar, sem `eval`/`script`/`steps`; retorno
`{hunt_id, status, mode, concurrency, barrier, results, durationMs}` com
parciais `ok:false` e cleanup dos Raptors da chamada. Schemas/retornos/erros de cada tool e pendências
(memória, sem IndexedDB, limites do TOTP, E2E real executado mas não via MCP
stdio) em [`INTEGRATION.md`](INTEGRATION.md) e [`TOOLS.md`](TOOLS.md).
