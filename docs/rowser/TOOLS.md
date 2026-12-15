# Rowser — Contrato das 9 tools-alvo

> Contrato de superfície para as fases 0–5. **Fase 0 não registra nenhuma tool nova** nem renomeia
> as 35 atuais (superfície MCP intocada; ver [`MCP.md`](MCP.md)). **Exceção posterior:** a
> integração registra 11 tools atrás de flag (default OFF: 10 do relay + `vault_totp` da
> página) — estado real em “Status de
> implementação” abaixo e em [`INTEGRATION.md`](INTEGRATION.md); o contrato original das seções
> segue intacto como alvo. Cada seção define alvo,
> mapeamento 1:1 para a tool atual (ou “novo — fase N”), args, retorno, erros, garantias e exemplo
> de chamada do agente. Identificadores em inglês; descrições em PT-BR. Segredos só via `vault://`.

## Tabela de mapeamento

| Tool alvo | Tool atual / base | Status | Fase de registro MCP |
|---|---|---|---|
| `spawn_raptor` | `tabs new` + `navigate` (sem isolamento) | parcial | 1 |
| `hunt` | `execute` (JS `Promise.all`) + `lease` | novo | 1 |
| `navigate` | `navigate` | direto (nome já igual) | 0 (já existe) |
| `ax_snapshot` | `snapshot` (DOM/aria) | evolução | 3 |
| `act` | `click`/`fill`/`type`/`press`/`select`/`hover`/`drag`/`scroll`/`dialog`/`upload` | composto | 1/3 |
| `vault_fill` | `fill_secret` | alias semântico | doc 0 / executável 5 (dual-name antes) |
| `request_flare` | `handoff` + `hitl` | parcial | 4 |
| `imprint_save` | — | novo | 2 |
| `imprint_clone` | — | novo | 2 |

Convenções gerais:
- Argumentos em um único objeto JSON (`arguments`); retorno em texto/JSON estruturado como nas
  tools atuais; refs de snapshot (`e12`, `a5`) e ids de tab/group continuam o contrato dos prompts.
- Erros nunca incluem segredo, valor de campo, captcha ou código; erro de segredo é genérico (403 /
  ref inválida / origem não permitida) sem oráculo.
- Toda tool respeita lease (`OPENCODE_BROWSER_LEASE_ENFORCE=write|all`) e registry anti-egresso da
  aba/Raptor quando aplicável.

## Status de implementação (integração @ `3cc43c1`, 2026-12-15)

> O contrato abaixo foi **preservado**; esta seção registra o que a integração
> real (`rowser-integration`, atrás de `OPENCODE_BROWSER_ROWSER_TOOLS=1` /
> `ROWSER_TOOLS=1`, default OFF) implementou, o que é parcial e o que ainda não
> existe. Detalhes em [`INTEGRATION.md`](INTEGRATION.md). Cada seção ganhou uma
> nota “Implementação atual” com as diferenças.
>
> **Fase 6 (2026-12-15, Wave 1 @ `b6398f3`): nenhuma tool nova.** O crate
> `rowser-engine` (`trait Engine`/`CdpEngine`, P6-05) é fronteira de
> biblioteca **não registrada** no relay/MCP e o scaffold `engine/**` (P6-04)
> é standalone: contagens **35/36 OFF e 46/47 ON intactas** por construção
> (gate final da fase re-mede). Contratos abaixo inalterados; ver
> [`P6-ENGINE.md`](P6-ENGINE.md).

| Tool alvo | Status real | Diferença-chave vs contrato original |
|---|---|---|
| `spawn_raptor` | Implementado atrás de flag | Um **processo Chromium por Raptor** (não contexto no perfil; 100 browser-contexts browser-level dentro do processo provados em `browser_context_lifecycle`/`send_browser_command`, `ace2d10` — interno, não é tool); retorna `raptor_id` + `tab`; erro tipado `isolated_context_not_available` sem fallback p/ perfil do usuário; Flank com `geolocation` + `proxyRef` (`vault://…`, binding `https://proxy.invalid`); egress/bypass/WebRTC via tool medidos ([`EGRESS-MEASUREMENTS.md`](EGRESS-MEASUREMENTS.md)); **407 autenticado via tool FECHADO** HTTP+CONNECT (`Fetch` pump, `a373bc7`) |
| `destroy_raptor` | Novo, implementado atrás de flag | Não estava nas 9; encerra abas + processo por `raptor_id` ou `tab` |
| `hunt` | Implementado atrás de flag (P1-09, `26b1b09`; `supervise` `dd41727`) | V1 mínimo **sem `steps`/`eval`/JS**: valida antes de spawnar; task só spawna Raptor isolado, abre `url`, reporta url/title e destrói o Raptor; `collectAll`/`failFast`/`barrier`/timeout com cleanup; arg opcional `supervise` (default `true`, só `CollectAll`, repõe ≤1× `driver_lost` com deadline restante — `hunt_kill_supervisor`) (ver §2, “Implementação atual”) |
| `navigate` | Existente, sem mudança | Opera na aba Raptor como tool de página comum |
| `ax_snapshot` | Implementado atrás de flag | Modos `compact`/`aria`/`ax`; **sem `value`** (nunca emitido, nem descendentes textuais de valor); caps `MAX_AX_NODES=20_000`/`MAX_AX_BYTES=2_000_000` com `ResourceExhausted`; `within`/`diff` não implementados; OOPIF limitação medida; p95 5k 375 ms O2/613 ms debug (`a269f65`) |
| `act` | Implementado atrás de flag (P3-07) | Por `ref` AX/`backendNodeId` (sem CSS de nome/id, sem JS, sem `secret_ref`); recheck `DOM.describeNode` anti-TOCTOU; texto nunca ecoado; lease gate inclui `act`; round-trip 58/58=100% medido (`67d0eb5`) |
| `vault_fill` | Implementado atrás de flag, parcial | **Alias que delega a `fill_secret`** (valor cru; TOTP não passa por ele) |
| `vault_totp` | Implementado atrás de flag (tool adicional) | Mesmos args/guardas de `fill_secret`; preenche código TOTP RFC 6238 (6/30/SHA-1) de seed base32; saída `[hidden: 6 characters]`; seed/código nunca no output |
| `request_flare` | Implementado atrás de flag, parcial | Aba Raptor: lease `HumanControl` via `FlareActor` (`8304a9c`), audit integrado; token out-of-band nunca exposto; aba não-Raptor: `handoff` legado; retorno só `{outcome}`, sem `resolvedAt` |
| `human_control` | Novo, implementado atrás de flag | Takeover nativo (`rowser-stream`) em aba Raptor: lease pausado, WS loopback, metadata/audit; token só out-of-band, nunca no output; `take_over` em lease `Paused` expirado renova a capability (`view:"renewed"`/`token_renewed`, schema frouxo, o anterior é superseded); `StreamMetrics` (RA-STREAM-07) expõe drop/coalesce counters no status JSON aditivo |
| `imprint_save` | Implementado atrás de flag, parcial | ChaCha20-Poly1305; crate `rowser-imprint`; store em disco 0600 **só com** `OPENCODE_BROWSER_IMPRINT_KEY` (senão memória); **IndexedDB não capturado** → `PartialCapture` explícito (`partial:true`) |
| `imprint_clone` | Implementado atrás de flag, parcial | Cookies antes de navegar + storage após load (isolated world, escopo/caps `ResourceExhausted`); ≥2 clones isolados e fonte imutável provados; verificação pós-clone best-effort; profile-copy P2-10 existe no crate mas **não wired** |

---

## 1. `spawn_raptor`

**Mapeamento:** parcial para `tabs new` (+ `navigate` opcional). Isolamento real é novo — **fase 1**.

**Args**
```json
{
  "url": "https://example.com",
  "id": "job-42-worker-1",
  "group": "job-42",
  "browser": "chrome",
  "allowedOrigins": ["https://example.com"],
  "readOnly": false,
  "flank": {
    "proxy": "http://proxy:8080",
    "proxyRef": "vault://team/proxy/credentials",
    "proxyBypassList": "<-loopback>",
    "timezone": "America/Sao_Paulo",
    "locale": "pt-BR",
    "viewport": { "width": 1280, "height": 720 },
    "userAgent": "opcional"
  }
}
```
- `url` opcional; `id`/`group` opcionais (chosen id como em `tabs new`); `flank` opcional (fase 1).
- Segredo de proxy nunca em texto claro nem inline: `flank.proxyRef` (string `vault://…`,
  opcional no schema) é resolvido pelo relay via secret resolver **antes do launch**, com
  binding a `https://proxy.invalid`; `flank.username`/`flank.password` são recusados, userinfo
  no `flank.proxy` com `proxyRef` recusa, e `flank_public`/output só reportam `"configured"`.

**Retorno**
```json
{
  "raptor_id": "r-7f3a",
  "tab": 12,
  "url": "https://example.com",
  "title": "Example Domain",
  "status": "ready",
  "group": "job-42",
  "flank": { "proxy": "configured", "timezone": "America/Sao_Paulo", "locale": "pt-BR" }
}
```
- `tab` é o id usado nas tools de página; `raptor_id` identifica o contexto isolado (fase 1).

**Erros**
- `flank` inválido/proxy recusado (407/502) → erro com status do proxy, sem credencial.
- Origem fora da allowlist/read-only → erro de política.
- Fase 0: `flank`/isolamento indisponível → erro explícito `isolated_context_not_available`
  (não fingir isolamento abrindo aba no perfil do usuário).

**Garantias**
- Fase 1: cookies/localStorage/IndexedDB não compartilhados entre Raptors (teste real); proxy/TZ/
  locale/viewport aplicados por contexto/processo; nenhum egress sem o proxy do Flank.
- Leitura/ação posteriores respeitam allowlist/readOnly; fechar Raptor descarta o contexto.

**Exemplo**
```text
spawn_raptor({ url: "https://example.com", id: "price-check-1", group: "price-check",
               allowedOrigins: ["https://example.com"] })
```

**Implementação atual:** implementado atrás de flag via
`browse_cdp::browser::launch_raptor` (P1-08, `38f9559`): **um processo Chromium
headless isolado por Raptor** (perfil temporário único criado atomicamente com
`chmod 0700`, porta DevTools efêmera, endpoint exigido loopback), registrado no
relay como driver `driver:cdp:<raptor_id>`; a primeira aba é direct e endereçável
pelo slug. `id` omitido gera `r-<8 hex>`. Falha de launch vira o erro tipado
`IsolatedContextUnavailable` (`isolated_context_not_available`) — **sem fallback**
para o perfil do usuário, sem aba aberta, perfil removido, proxy nunca no erro.
Retorno confere com o contrato
(`raptor_id`, `tab`, `url`, `title?`, `status:"ready"`, `group?`, `flank?` com
proxy só `"configured"`; `flank.geolocation` ecoado quando configurado).
Diferenças: isolamento é **processo-por-Raptor**, não
`BrowserContext` no perfil compartilhado (provado só em protótipo; pela extensão
é recusado — ver [`CDP-LIMITS.md`](CDP-LIMITS.md), P1-11); **`flank.proxyRef`
implementado** (`a373bc7`): schema opcional `vault://…` (exige `flank.proxy` sem userinfo),
resolução via secret resolver antes do launch com binding `https://proxy.invalid`
(resolver real deve vincular o ref a essa origem; capability-mint falha fechado), valor
zeroizado/`Debug` redigido, nunca em argv/URL/log/output; o `RaptorDriver` arma
`Fetch.enable{handleAuthRequests:true}` pré-navigate e pump dedicado responde
`Fetch.authRequired` `source=Proxy` com `continueWithAuth` e `Fetch.requestPaused` com
`continueRequest` (401 de origem → `Default`). Sem PAC; SOCKS5/Digest/NTLM auth não medidos;
sessão filha best-effort. `executable` do Flank não é exposto pela tool
(resolução por env/`PATH`). Flank completo por Raptor (P1-10): TZ/locale/UA/
viewport/`geolocation` aplicados na sessão do Raptor e provados em Chrome real
(`raptor_flank`, `spawn_raptor`, `rowse_e2e`); `Browser.grantPermissions` de
geolocation é browser-level **dentro do processo dedicado** do Raptor.
Egresso/bypass/WebRTC pelo caminho da tool medidos em
[`EGRESS-MEASUREMENTS.md`](EGRESS-MEASUREMENTS.md) (`4287ddc` + `a373bc7`); **407 autenticado
via tool FECHADO**: HTTP `proxied-ok` e HTTPS CONNECT autenticado com túnel TLS bytes>0
(página TLS não carrega por cert self-signed sem flag insegura — limite honesto).

---

## 2. `hunt`

**Mapeamento:** novo — **fase 1**. Base: `execute` (Promise.all ≤16) + `lease` + scheduler do Pack.

**Args**
```json
{
  "tasks": [
    { "id": "a", "url": "https://example.com/a", "flank": { "timezone": "America/Sao_Paulo" },
      "steps": [ { "tool": "snapshot", "args": {} } ] },
    { "id": "b", "url": "https://example.com/b",
      "steps": [ { "tool": "vault_fill", "args": { "secret_ref": "vault://browser/site/password", "selector": "#pw" } } ] }
  ],
  "concurrency": 8,
  "barrier": true,
  "timeoutMs": 120000,
  "flank": { "locale": "pt-BR" }
}
```
- `tasks[]`: alvo + `steps` opcionais (chamadas de tools com `args`; `tab`/`raptor_id` injetados
  pelo scheduler); `flank` pode ser global ou por tarefa.
- `concurrency` default seguro (Pack), teto por host; `barrier` default `true`.

**Retorno** (barreira: só sai quando todas terminam/falham)
```json
{
  "hunt_id": "h-01",
  "results": [
    { "id": "a", "raptor_id": "r-1", "tab": 12, "ok": true, "output": "..." },
    { "id": "b", "raptor_id": "r-2", "tab": 13, "ok": false, "error": "origin_not_allowed" }
  ],
  "startedAt": "2026-12-15T00:00:00Z",
  "durationMs": 8123
}
```
- Falha parcial ≠ falha total: o Hunt retorna `results` completos; `ok:false` por tarefa com
  `error` genérico. Se `barrier:false`, retorna `hunt_id` e resultados parciais + status via
  `job_status`.

**Erros**
- `tasks` vazio/duplicado, `concurrency` fora do cap, timeout global → erro de validação (antes de
  disparar qualquer Raptor).
- Cancelamento cooperativo (como `job_cancel` do scrape) encerra tarefas pendentes.

**Garantias**
- Cada Raptor do Hunt tem contexto isolado (fase 1), lease/fencing próprios; stored secrets só via
  `vault_fill`/`fill_secret` (nunca em `steps.args`); mesma regra anti-egresso por aba; telemetria
  sem segredo. Nenhum irmão para se um Raptor entrar em Flare (fase 4).

**Exemplo**
```text
hunt({ tasks: [ { url: "https://example.com/a" }, { url: "https://example.com/b" } ],
       concurrency: 2, barrier: true })
```

**Implementação atual (P1-09, `26b1b09`, merge `606c540`):** implementado atrás da
flag em `rowse_tools()` sobre `rowser-pack`/`rowser-raptor` (P1-06/07/13). Contrato
real v1 — **diferente do exemplo original acima, que segue preservado como alvo**:
`tasks` 1..8, cada task só com `id?` (slug; gerado `t1`… se omitido), `url?`
(http/https/`about:blank`; `javascript:`/`data:`/credencial na URL/`vault://` recusados)
e `flank?` (mesclado sobre o `flank` global); `concurrency` 1..8 (default 1);
`mode` `collectAll` (default) | `failFast`; `timeoutSeconds` 1..3600 (default 120);
`barrier` (default `true`, exige `concurrency >= tasks`). **Sem `eval`/`script`/`steps`/
`expression`** — recusados explicitamente: hunt v1 não executa JS nem `steps` de tools;
a task spawna o Raptor isolado, abre a `url`, lê url/title e destrói o Raptor ao terminar.
Tudo é **validado antes de spawnar qualquer Raptor** (campos desconhecidos, tasks, modos,
flanks, ids em uso). Retorno `{hunt_id, status, mode, concurrency, barrier, results,
durationMs}`; parciais voltam `ok:false` por task (`collectAll`); `failFast` cancela
irmãos sem spawnar mais; timeout global cancela e drena — cleanup destrói os Raptors da
chamada em erro/falha. O `tab` de cada resultado já não existe ao voltar. Scheduler/barreira
da crate seguem validados com fakes nos testes da crate (p95 barrier 8 ~0,9–1,2 ms, fake).
**Supervisor (`dd41727`):** arg opcional `supervise` (default `true`, efetivo só em
`collectAll`; `failFast` nunca repõe) — task `Failed` com `driver_lost` (probe de
liveness: entry conectada + tab + `frames()` bounded) é reposta ≤1× com o deadline
restante e novo `raptor_id` (`replaced:true`, `previous_error:"driver_lost"`);
URL recusada não retenta. Provado em teste único com Chrome real morto mid-Hunt
(`hunt_kill_supervisor`); irmã segue, cleanup 0 processos/perfis. Soak 1 h do harness `hunt`/pack medido @ `9bef366` (485524 hunts/3884192 tasks, RSS slope -0,1 kB/s, 7 passed EXIT:0) — ver `INTEGRATION.md` §7.

---

## 3. `navigate`

**Mapeamento:** direto para `navigate` (nome já igual); **fase 0** já existe.

**Args**
```json
{
  "url": "https://example.com",
  "tab": 12,
  "action": "goto",
  "waitUntil": "domcontentloaded",
  "timeout": 30000,
  "group": "task-x",
  "allowedOrigins": ["https://example.com"],
  "readOnly": false,
  "keepOpen": false,
  "browser": "chrome"
}
```
- `action`: `goto` (default) | `back` | `forward` | `reload`; `tab` opcional (sem tab abre nova);
  `allowedOrigins`/`readOnly`/`group` para sessão/aba.

**Retorno**
```json
{
  "tab": 12,
  "url": "https://example.com/",
  "title": "Example Domain",
  "status": "ok",
  "navigated": true,
  "from": "about:blank",
  "redirects": [],
  "newTabs": [],
  "challenge": null
}
```
- Campos opcionais presentes quando aplicável (redirects/newTabs/warning; `challenge` em detector
  de desafio).

**Erros**
- URL inválida / origem fora da allowlist / bloqueio de rede / timeout → erro estruturado; nunca
  ecoa segredo em URL (URLs com `vault://` não são aceitas aqui; usar `vault_fill`).

**Garantias**
- Mesmas da tool atual: aba em group (fora do caminho do usuário), read-only quando pedido,
  allowlist de origens https; lease `all` gateia `navigate` quando habilitado.

**Exemplo**
```text
navigate({ url: "https://example.com", group: "task-x", waitUntil: "domcontentloaded" })
```

**Implementação atual:** sem tool nova — é a `navigate` existente. Numa aba
retornada por `spawn_raptor`, ela opera como nas demais abas do relay (o driver
é o `CdpTabDriver` do processo Raptor). Contrato inalterado.

---

## 4. `ax_snapshot`

**Mapeamento:** evolução de `snapshot` (hoje outline DOM/aria com refs); AXTree CDP com
`backendNodeId`+bounds é novo — **fase 3** (snapshot atual preservado).

**Args**
```json
{
  "tab": 12,
  "within": "main",
  "interactive": true,
  "find": "Sign in",
  "depth": 8,
  "maxItems": 200,
  "mode": "compact",
  "includeBounds": false,
  "diff": false
}
```
- `mode`: `compact` (default; AXTree filtrado) | `aria` (compatível com snapshot atual) |
  `ax` (JSON com role/name/state/bounds/backend_node_id). `includeBounds` e `diff` sob demanda
  (SoM/checkpoint).

**Retorno**
- Texto outline com refs estáveis `eN` (ex.: `e12 button "Sign in" [bounds=...]`) e, em `mode:ax`,
  JSON `{ nodes: [{ ref, backend_node_id, role, name, value?, state?, bounds? }], truncated }`.
- `diff:true` devolve só diferenças desde o snapshot anterior do tab (refs persistentes).

**Erros**
- `tab` inexistente / nó detached / timeout → erro; árvore grande sem `maxItems` é truncada e
  sinaliza `truncated: true` (nunca despeja HTML cru).

**Garantias**
- Ref `eN` continua contrato; ignora nós invisíveis/ocultos; OOPIFs cobertos via sessão do frame ou
  limitação documentada; meta de aceite: ≥80% menos tokens que HTML cru, com `snapshot` atual
  inalterado para `mode:"aria"`.

**Exemplo**
```text
ax_snapshot({ tab: 12, interactive: true, maxItems: 100 })
```

**Implementação atual:** implementado atrás de flag em `rowse.rs`, via
`TabDriver::protocol_send` (`Accessibility.getFullAXTree`). Modos: `compact`
(default; linhas `- e12 button "Save" [disabled] @x,y WxH`), `ax` (JSON
`{nodes:[{ref, backend_node_id, role, name, state, bounds?}], count,
truncated}`) e `aria` (delega à tool `snapshot` registrada). Diferenças vs
contrato: **nunca emite `value`** — nem redactado, o valor nem é coletado
(names truncados a 100 chars); bounds `DOM.getBoxModel` com fallback
`DOM.getContentQuads` (`includeBounds` default `true`); budgets `maxItems`
(default 200, clamp 1..1000) e `maxTokens` (default 2000, clamp 100..20000,
heurística `maxTokens*4` chars — tokenizer real/modelo-alvo: LA-P0-03 medido (`o200k` provisório; erro 42,88% no AX → LA-P1-03), `maxTokens*4` continua) com
`truncated`; `output_schema` declarado (LA-P0-01, `c00ac0f`): descreve o objeto JSON de
`mode:"ax"`; `compact`/`aria` seguem texto puro sem `structuredContent` (nunca viram
`schema_mismatch`/erro); **`within`/`diff` não implementados** e
fora do schema atual. Conteúdo OOPIF pode ficar fora (sessão principal; ver
[`INTEGRATION.md`](INTEGRATION.md)).

**Limites medidos (P3-11, `a269f65`; bench de poda `e49b9fb`) — detalhe em
[`PERCEPTION.md`](PERCEPTION.md):**
- Caps fail-closed: `MAX_AX_NODES = 20_000` sobre a árvore crua antes de processar e
  `MAX_AX_BYTES = 2_000_000` sobre a saída projetada **antes de serializar**; estouro →
  `ResourceExhausted:` + nome do cap, nunca nó/valor. Fixture de 5k = 5007 nós; saída default
  medida 186 nós/7.959 bytes; testes fake de 20.001 nós e role de 2 MB.
- Poda `prune_ax_nodes`: focused nunca podado; role acionável com backend id nunca podado
  (mesmo `ignored`); `ignored` fora disso descartado; descendentes textuais de role com valor
  descartados. Nome ≤100 chars. Proptest determinístico: 2 testes/300 árvores (`ax_props`).
- Bounds: `DOM.getBoxModel` por nó, fallback `DOM.getContentQuads`, janela de 16 chamadas
  concorrentes; `includeBounds` default `true`.
- p95 5k nós loopback: **375 ms** (O2, n=30, default compact+bounds) / 613 ms debug; budget do
  gate 500 ms O2, 1000 ms debug. Bench isolado da poda em release: p50 2,87 ms/p95 9,37 ms.
- `mode:"aria"` é **byte-idêntico** ao `snapshot` atual (Chrome real, canários; `snapshot`
  intocado).
- OOPIF: `ax_oopif_limitation` mediu iframe same-origin **fora** do AX principal
  (`snapshot`/`aria` alcançam) → limitação documentada; não prometer cobertura OOPIF.
- Tokens: corpus de 12 páginas reais, mediana de redução **92,30%** em `o200k_base`
  (alvo provisório); `maxTokens` continua heurística `chars/4` (erro medido 42,88% no AX →
  LA-P1-03 disparado). Ver [`PERCEPTION-TOKENS.md`](PERCEPTION-TOKENS.md).

---

## 5. `act`

**Mapeamento:** composto sobre `click`, `fill`, `type`, `press`, `select`, `hover`, `drag`,
`scroll`, `dialog`, `upload` — **fase 1/3** (mantém as granulares).

**Args**
```json
{
  "tab": 12,
  "action": "click",
  "ref": "e12",
  "selector": null,
  "x": null,
  "y": null,
  "text": null,
  "key": null,
  "url": null,
  "files": [],
  "waitAfter": "auto"
}
```
- `action`: `click|dblclick|fill|type|press|select|hover|drag|scroll|dialog|upload`.
- Alvo por `ref` (preferido), `selector` ou `x,y`; parâmetros específicos da sub-ação no mesmo
  objeto (`text` para fill/type, `key` para press, `values`/`value` para select, `to` para drag,
  `files` para upload).

**Retorno**
```json
{
  "ok": true,
  "action": "click",
  "target": "e12",
  "aftermath": { "urlChanged": false, "navigated": false, "dialog": null, "challenges": [] }
}
```
- Resultado da sub-ação + `aftermath` (o que mudou na página); em erro, preserva o erro da tool
  granular.

**Erros**
- `action` desconhecido, alvo ausente/ambíguo, ref expirada, elemento não interativo → erro claro;
  recusa de lease/segredo propaga o erro da tool interna.

**Garantias**
- Delega às tools granulares, herdando guardas: `fill`/`type` nunca transportam segredo (usar
  `vault_fill`); `eval`/`webmcp`/capturas continuam bloqueados com segredo na aba; lease `write`
  gateia a ação no tab.

**Exemplo**
```text
act({ tab: 12, action: "click", ref: "e12" })
```

**Implementação atual:** implementado atrás de flag (P3-07, `0704832`; lease gate
`48805e8`). Diferenças vs o contrato original acima (preservado como alvo): o alvo é
**só** `ref` (`eN` do `ax_snapshot`) e/ou `backend_node_id` — `selector`, `x`/`y`
soltos, JS e `secret_ref` são **recusados** antes de dispatch; sem CSS derivado de
nome/id da página. Toda chamada recheca `DOM.describeNode` no backend id (TOCTOU:
detached/navegação → stale, nada despachado). Ações: click/dblclick/fill-setValue/
type/press-key/hover/select/scroll/focus; texto digitado nunca é ecoado (só
contagens) e nada entra no secret registry da aba. `act` está no lease de escrita
junto de `vault_fill`/`vault_totp`. Limitações: frame principal (OOPIF pode falhar),
refs `aria` não resolvem, sem hit-test, sem upload/drag/dialog. Evidência:
`rowse_tools` 18 + `rowse_act_e2e` 1 (Chrome real).
**Round-trip medido (P3-10, `67d0eb5`):** `ax_roundtrip` **58/58 = 100%** ≥95% em 16 roles
(button/link/textbox/searchbox/spinbutton/slider/checkbox/radio/combobox/switch/tab/menuitem/
menuitemcheckbox/menuitemradio/option/listbox), denominador fixado pelo 1º snapshot com 9
`<option>` de select fechado excluídos por `no_box` e contados; probe inicial 91,23%. É fixture
loopback benigna (sem SPA/re-render/navegação) — não promete a mesma taxa na web real.

---

## 5a. `screenshot{som:true}` (opção adicional, P3-08)

**Mapeamento:** não é tool nova; é um param booleano `som` (default `false`) da tool
`screenshot` existente. Contagem intacta: `browse-capture::tools()` = 11; relay 35/36 OFF e
46/47 ON inalterados.

- Só **viewport PNG**: recusa `format` jpeg/webp, `fullPage`, `clip`, `ref`/`selector`;
  incompatível com `labels`; `scale`/`path` valem.
- Saída: PNG com overlay numerado + `som: [{n, backend_node_id, role, name, bounds}]`
  (1..N, ordem de leitura, cap 80, nome ≤80 chars, bounds viewport CSS).
- **B10 primeiro:** senha revelada recusa antes de capturar/ler AX (sem imagem e sem mapa);
  re-mascarado volta a funcionar.
- Não é percepção primária (`snapshot`/`ax_snapshot` seguem o caminho principal).
- Limites: main frame/OOPIF, cap fixo 80, tags podem sobrepor, até 80 bounds sequenciais sem
  p95 medido. Evidência: 6 testes `som` (5 Chrome) + 72 lib + 91 regressão. Detalhe em
  [`SOM.md`](SOM.md).

---

## 6. `vault_fill`

**Mapeamento:** alias semântico direto de `fill_secret` — **doc na fase 0**, dual-name executável
quando `rowser-vault` chegar (fase 5).

**Args**
```json
{
  "tab": 12,
  "secret_ref": "vault://browser/media/password",
  "ref": "e5",
  "selector": null,
  "timeout": 10000
}
```
- Exige `secret_ref` (padrão `vault://browser/<mídia>/<campo>`) e alvo `ref` (ref de snapshot) ou
  `selector`/`target_ref`; `force`/`timeout` opcionais (sem expor valor).

**Retorno**
```json
{ "ref": "vault://browser/media/password", "target": "e5", "filled": "[hidden: 21 characters]" }
```
- `[hidden: N characters]` é a **única** informação de tamanho permitida.

**Erros**
- Ref fora do formato `vault://` / origem não permitida / field-hash (`fh`) divergente /
  capability inválida/replayed / resolver indisponível → erro genérico (403/502), sem valor e sem
  oráculo que distinga segredo errado.

**Garantias**
- Resolução dentro do relay (adapter/OpenBao); bind `ref/origin/tab/fh`; capability HMAC v1
  single-use + replay cache; TOCTOU recheck de frame/generation no instante do fill; resolve 1×
  mesmo com retry; origem do frame ∈ origens do ref e allowlist da aba; texto só em `type` de
  campo aceito; registry de segredo por aba ativa guardas anti-egresso; nada de reveal/log/snapshot;
  segredo zeroizado no core (fase 5 reforça com `rowser-vault`).
- Segredos de proxy/OTP seguem a mesma ref; TOTP é resolvido na tool `vault_totp` e o OTP tem
  `resolve_before_flare` crate-level (P5-07, [`OTP.md`](OTP.md)) — o wiring no `request_flare`
  ainda não foi feito; mailbox real = `handoff`.

**Exemplo**
```text
vault_fill({ tab: 12, secret_ref: "vault://browser/media/password", selector: "#password" })
```

**Implementação atual:** implementado atrás de flag como **alias que delega**:
procura a `fill_secret` registrada no relay e chama com contexto/args intactos
(mesma resolução cega, capability/lease/guardas e saída
`[hidden: N characters]`). `output_schema` espelha o de `fill_secret`
(`browse-page`; LA-P0-01, `c00ac0f` — duplicado porque o original é `pub(crate)`,
com teste de igualdade). Sem `fill_secret` registrada → erro claro; nenhum
caminho novo de leitura de segredo. A crate `rowser-vault` (`SecretValue`
zeroizado; TOTP RFC 6238 com relógio injetado) é dependência do relay/página;
o fill TOTP é a tool separada `vault_totp` abaixo.

### `vault_totp` (tool adicional além das 9, atrás da mesma flag)

**Mapeamento:** não está nas 9 tools-alvo; é o caso TOTP do pilar Vault (fase 5)
exposto como tool própria.

**Args:** idênticos a `fill_secret` (`tab!`, `secret_ref?`/`ref?` quando
`vault://`, `target_ref?`/`selector?`, `force?`, `timeout?`).

**Retorno:** `{ref, target, filled: "[hidden: 6 characters]"}`.

**Diferenças vs `vault_fill`/`fill_secret`:** a seed resolvida é decodificada de
base32 e o campo recebe o código TOTP RFC 6238 (SHA-1, 6 dígitos, passo 30 s) do
step atual em vez da seed. Mesma resolução cega, capability/lease/origem,
recheck TOCTOU e retry. Seed e código nunca aparecem no output, em erros ou
logs; só o código é registrado no registry da aba para scrub. Seed inválida
(não-base32, vazia, <128 bits) → erro genérico e nada preenchido. Base32
estrito do `rowser-vault`: maiúsculas, sem espaços internos.

---

## 7. `request_flare`

**Mapeamento:** parcial para `handoff` (+ `hitl` start/frame/click); pausa por Raptor
`PausedForHuman` + túnel single-use é **fase 4**.

**Args**
```json
{
  "tab": 12,
  "message": "Resolva o captcha e clique em Continue",
  "timeoutSeconds": 600
}
```
- Pausa **somente** o tab/Raptor que pediu; bloqueia a chamada até o humano concluir, expirar
  (`timeoutSeconds`, default 600) ou cancelar.

**Retorno**
```json
{ "outcome": "resumed", "resolvedAt": "2026-12-15T00:00:00Z" }
```
- `outcome`: `resumed` | `timeout` | `cancelled`; o agente retoma na mesma aba. Nenhum captcha,
  código, senha ou frame é retornado como texto.

**Erros**
- `tab` inexistente / já em outra sessão HITL / timeout inválido → erro; se o operador desconectar,
  `cancelled`/erro sem derrubar irmãos do Pack.

**Garantias**
- Irmãos do Pack/Hunt continuam executando; túnel efêmero single-use com TTL curto, destruído ao
  resolver/timeout; stream atual na primeira entrega (WebRTC/QUIC depois); guarda de senha
  revelada (B10) impede captura com campo visível; logs sem segredo/código. `hitl` granular pode
  ser usado como fallback estruturado.

**Exemplo**
```text
request_flare({ tab: 12, message: "Faça login/2FA no site e clique em Continue" })
```

**Implementação atual (`8304a9c`, p4-relay):** implementado atrás de flag. Em aba
**Raptor** usa o lease nativo `HumanControl` via `FlareActor` (`run_flare`): cria
lease, audita `opened`/`paused`, mostra o card in-tab e resolve uma vez
(`continued→resumed`, `timeout→timeout`, `cancelled/closed/released/revoked→cancelled`);
o token fica out-of-band e é descartado no fim, **nunca** no resultado/erro/audit.
Aba não-Raptor/extensão usa o `handoff` legado (adapter explícito), e sem relay cai
em `ctx.browser.handoff`. Retorno só `{outcome}` (**sem `resolvedAt`** do exemplo
original); `timeoutSeconds` 1..3600 (default 600). O transporte WebRTC/QUIC da
fase 4 **não** foi iniciado. Detalhe em [`FLARE-AUDIT-TUNNEL.md`](FLARE-AUDIT-TUNNEL.md) §8.3.

---

### `human_control` (tool adicional além das 9, atrás da mesma flag)

**Mapeamento:** não está nas 9 tools-alvo; é a superfície de produto do
HumanControl/Flare Handoff (fase 7, [`HUMAN-CONTROL.md`](HUMAN-CONTROL.md))
ligada ao relay atrás da flag Rowser. `request_flare`/`handoff` continuam como
fallback.

**Args**
```json
{
  "action": "request",
  "tab": 12,
  "challenge_kind": "captcha",
  "timeoutSeconds": 60,
  "region": { "x": 0, "y": 0, "width": 320, "height": 200 }
}
```
- `action!`: `request` | `take_over` | `release` | `status`.
- `tab` obrigatório para `request`/`take_over`; `release`/`status` aceitam
  `challenge_id` ou `tab`.
- `raptor_id`/`origin` são opcionais e apenas **conferidos** contra a aba
  (divergência = erro; a aba é autoritativa).
- `challenge_kind`: rótulo do desafio (`captcha`, `2fa`, `consent`,
  `generic` default).
- `timeoutSeconds`: TTL do capability inicial (1..300, default 60); o deadline
  de pausa do lease é do engine (default 600 s).
- `region`: região CSS opcional para stream com crop server-side; default é o
  viewport inteiro.

**Retorno (metadata, nunca o token)**
```json
{
  "challenge_id": "…", "state": "paused", "raptor_id": "r-e2e-1",
  "tab_id": "12", "origin": "https://example.com", "expires_unix": 0,
  "agent_paused": true, "ws_url": "ws://127.0.0.1:PORT/",
  "view": "crop", "crop": { "x": 0, "y": 0, "width": 320, "height": 200 },
  "token_delivery": "out_of_band"
}
```
- `status` devolve `{sessions, ws_url, challenges:[{…, audit:[…]}]}` com audit
  só de metadados; `release` devolve o lease final (`resumed`) e
  `agent_paused:false`.

**Erros**
- Aba que não é Raptor (extensão/perfil) → erro de escopo; aba Raptor sem
  origem http(s) navegada → erro; `raptor_id`/`origin` divergentes → erro.
- Lease já ativo para a sessão (`busy`); `challenge_id` inexistente/terminal;
  ação desconhecida.

**Garantias**
- Token/capability **nunca** na saída do tool, em audit, evento ou erro; o
  `Display` do erro é genérico. Entrega out-of-band (webhook de metadata ou
  gancho interno de painel/teste).
- Escopo por Raptor + aba + origem + challenge; o servidor só autentica a
  sessão que ele mesmo registrou; token single-use com TTL, replay cache,
  revogação e rate-limit.
- `GatedTab` recusa escritas semânticas do agente durante o lease (leituras
  passam); o gate de `protocol_send`/dispatch foi fechado no p4-relay e o do
  driver/`check_lease` no p4-core (ver “Implementação atual”; o `execute` real
  não é linkado nos testes do relay).
- `request`/`take_over` pausam o agente; `release` retoma. Irmãos não pausam.

**Exemplo**
```text
human_control({ action: "request", tab: 12, challenge_kind: "captcha" })
→ { challenge_id, state: "paused", ws_url, … }   # token vai out-of-band
human_control({ action: "release", challenge_id })
→ { state: "resumed", agent_paused: false, … }
```

**Implementação atual:** mergeado na integração @ `3cc43c1` (`659309c`):
`browse-relay/src/human_control.rs` sobre o crate `rowser-stream` (StreamServer
loopback `127.0.0.1:0`, pause/resume do lease, crop pixel por `register_tab_cropped`
quando `region` é dada). O token **nunca** está no output/audit/erro: entrega
out-of-band via `take_pending_token` (gancho interno de painel/teste, uso único)
ou `WebhookNotifier` (só metadados). **Pós-p4-core (`00ddb3e`):** `take_over` em
lease `Paused` sem controlador com capability expirada renova o token single-use e
devolve `view:"renewed"` + `token_renewed:true` (schema frouxo; entrega OOB; o token
anterior é superseded; o deadline da pausa não muda). Limites honestos: o gate
`GatedTab` cobre a superfície semântica e, **desde `8304a9c` (p4-relay)**,
`protocol_send` checa o lease, o dispatch recusa tools de página durante a pausa
(allowlist mínima) e o B10 está no stream (`FrameGate`); **desde `00ddb3e`
(p4-core)** o `GuardedTabDriver::protocol_send`/`check_paused` e o
`RelayBrowser::check_lease` fecham o raw CDP e o `execute` aninhado
(`nested_execute_gate`). Restam: `execute` real não linkado nos testes do relay,
`foreground`/`bringToFront` fora do `check_lease` (pré-existente), estado em
memória, WS/JPEG sem TLS e knobs de TTL token×pausa separados (renovação sob
demanda). Ver [`HUMAN-CONTROL.md`](HUMAN-CONTROL.md) e
[`FLARE-AUDIT-TUNNEL.md`](FLARE-AUDIT-TUNNEL.md) §8/§8.8.

---

## 8. `imprint_save`

**Mapeamento:** novo — **fase 2**.

**Args**
```json
{
  "raptor_id": "r-7f3a",
  "tab": 12,
  "name": "site-logged-in",
  "origins": ["https://example.com"]
}
```
- Identifica o Raptor/aba; `origins` opcional para escopar cookies/storage (default: origens
  relevantes do Raptor); `name` é rótulo não secreto.

**Retorno**
```json
{
  "imprint_id": "imp-91",
  "name": "site-logged-in",
  "sha256": "<hex do ciphertext>",
  "entries": 42,
  "bytes": 18123,
  "encrypted": true,
  "algorithm": "age"
}
```
- Estado cifrado em repouso; disco/log recebem só ciphertext + sha256/metadados. Cookies via
  `Storage.*`, localStorage via JS; IndexedDB por dump custom ou perfil dedicado (limitação
  documentada na fase 2).

**Erros**
- Raptor/aba inexistente, origem fora do escopo, falha de cifra/chave → erro sem dump de estado;
  nunca serializa cookie/token em erro.

**Garantias**
- Nada em texto claro no snapshot/log/resultado; chave fora do snapshot; `zeroize` dos buffers;
  snapshot pertence à sessão/projeto que o salvou (acesso ao `imprint_id` é explícito).

**Exemplo**
```text
imprint_save({ raptor_id: "r-7f3a", tab: 12, name: "site-logged-in" })
```

**Implementação atual:** implementado atrás de flag, parcial. Captura só em aba
direct Raptor (extensão/perfil recusados): cookies (`Storage.getCookies`,
fallback `Network.getAllCookies`, filtro por `origins`) + local/sessionStorage
via `Runtime.evaluate`. Cifra **ChaCha20-Poly1305** (não age, como no exemplo
original), nonce aleatório de 12 bytes, AAD `{imprint_id}|{origin}|1`, `sha256`
do ciphertext; retorno confere (`algorithm:"chacha20poly1305"`). Diferenças:
envelope fica **em memória do processo** (`Mutex<HashMap>`), não em disco —
restart perde imprints; chave é `OPENCODE_BROWSER_IMPRINT_KEY` (base64, 32
bytes) ou process-local aleatória; **IndexedDB não é capturado** — a captura declara
`PartialCapture` explícito (`partial:true`) em vez de cópia silenciosa (P2-04).
Com env key estável o envelope persiste atômico 0600 só-cifrado (P2-06, `persisted:true`);
sem ela, só memória do processo (`persisted:false`). Ver [`IMPRINT.md`](IMPRINT.md).

---

## 9. `imprint_clone`

**Mapeamento:** novo — **fase 2**.

**Args**
```json
{
  "imprint_id": "imp-91",
  "count": 2,
  "flank": { "timezone": "America/Sao_Paulo", "locale": "pt-BR" },
  "url": "https://example.com/account"
}
```
- `count` default 1 (cap do Pack); `flank` opcional por clone (ou lista); `url` opcional para abrir
  já na página alvo.

**Retorno**
```json
{
  "imprint_id": "imp-91",
  "raptor_ids": ["r-8a", "r-8b"],
  "tabs": [21, 22]
}
```
- Raptors prontos/logados, **isolados entre si** (cookies/storage distintos após o clone).

**Erros**
- `imprint_id` inexistente/decriptação falhou → erro genérico sem estado; `count` acima do cap →
  validação; origem não confiável/autorização ausente → recusa.

**Garantias**
- Hidrata cada Raptor isolado (contexto/processo próprio); nunca compartilha jar de cookies entre
  clones; respeita Flank (proxy/TZ/locale/viewport) e allowlist; segredos/tokens nunca saem do
  processo para o modelo nem para log; clone só de Imprint explicitamente nomeado (agente não
  herda sessão de outra tarefa).

**Exemplo**
```text
imprint_clone({ imprint_id: "imp-91", count: 2, url: "https://example.com/account" })
```

**Implementação atual:** implementado atrás de flag, parcial. Lookup estrito por
`imprint_id` **em memória** (id desconhecido → erro antes de spawnar; restart
perde). Por clone: processo/perfil novos, cookies via `Storage.setCookies`
**antes** de navegar, navegação para `url` ou 1ª origem salva, espera
`readyState==complete` (~10 s), storage restaurado pós-navegação e verificação
best-effort. `count` default 1, clamp 1..8. Falha em qualquer clone encerra os
clones da chamada. O lookup também lê o store 0600 quando configurado (P2-06):
disco presente-mas-corrompido é erro, nunca “não achado”.

**Tools novas fora deste contrato:** `destroy_raptor` (implementada atrás de
flag; `{raptor_id?|tab?}` → `{destroyed:true, raptor_id, tab}`; encerra abas e o
processo do Raptor via `disconnect_driver` com quit, exigida para não vazar
processos após `spawn_raptor`/`imprint_clone`) e `vault_totp` (acima).
