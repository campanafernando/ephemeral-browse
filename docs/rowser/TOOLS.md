# Rowser — Contrato das 9 tools-alvo

> Contrato de superfície para as fases 0–5. **Fase 0 não registra nenhuma tool nova** nem renomeia
> as 35 atuais (superfície MCP intocada; ver [`MCP.md`](MCP.md)). Cada seção define alvo,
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
    "proxy": "http://user:pass@proxy:8080",
    "proxyBypassList": "<-loopback>",
    "timezone": "America/Sao_Paulo",
    "locale": "pt-BR",
    "viewport": { "width": 1280, "height": 720 },
    "userAgent": "opcional"
  }
}
```
- `url` opcional; `id`/`group` opcionais (chosen id como em `tabs new`); `flank` opcional (fase 1).
- Segredo de proxy nunca em texto claro: aceitar `proxyRef: "vault://..."` resolvido pelo relay
  (não logar URL com credencial).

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
- Segredos de proxy/OTP seguem a mesma ref; TOTP/OTP resolvidos antes do Flare (fase 5).

**Exemplo**
```text
vault_fill({ tab: 12, secret_ref: "vault://browser/media/password", selector: "#password" })
```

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
