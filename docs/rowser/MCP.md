# Rowser — Superfície MCP e taxonomia Swarm

> Fase 0: **zero mudança na superfície MCP**. O servidor continua registrado como `browse` no
> `opencode.json`; nomes, schemas, descrições, instructions e skill (`skill://browse/SKILL.md`) são
> os mesmos de `5d70108`. Os 9 nomes-alvo de [`TOOLS.md`](TOOLS.md) são contrato de evolução, não
> tools registradas ainda.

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
| 25 | `screenshot` | capture | Raptor (captura) | Guarda de senha revelada (B10); scrubbing. |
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
| `spawn_raptor` | `tabs new` + `navigate` (sem isolamento) | parcial — isolamento novo na Fase 1 |
| `hunt` | `execute` + `lease` | novo — Fase 1 |
| `navigate` | `navigate` | direto (nome já igual) |
| `ax_snapshot` | `snapshot` (DOM/aria) | evolução — Fase 3 (AXTree CDP) |
| `act` | `click`/`fill`/`type`/`press`/`select`/`hover`/`drag`/`scroll`/`dialog`/`upload` | composto — Fase 1/3 |
| `vault_fill` | `fill_secret` | alias semântico direto — Fase 0 doc / Fase 5 crate vault |
| `request_flare` | `handoff` + `hitl` | parcial — pausa por Raptor na Fase 4 |
| `imprint_save` | — | novo — Fase 2 |
| `imprint_clone` | — | novo — Fase 2 |

Regra: aliases só entram na superfície MCP quando forem semanticamente verdadeiros (não expor
`spawn_raptor` como `tabs new`). Nomes antigos ficam preservados (alias/dual-name) durante a
migração de prompts/automações.
