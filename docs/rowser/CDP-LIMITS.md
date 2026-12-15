# Rowser — limite do relay `chrome.debugger` (P1-11)

> Spike medido em 2026-12-15 na worktree `/tmp/opencode/p1-limits` (branch `p1-limits` @
> `eedf12d`). Escopo: o que a extensão/relay (`chrome.debugger`) expõe ou recusa para
> `Target.createBrowserContext`/`disposeBrowserContext`, proxy por contexto, `Fetch` auth,
> screencast/input e sessões/abas. Nada aqui toca o relay vivo `:19988`, o browser do operador,
> `opencode.json`, OpenBao/painel ou `/root/.local/bin`.
>
> Marcação: **[E]** medido nesta spike · **[C]** lido no código (repo ou Chromium) ·
> **[P]** recomendação/decisão. Fontes externas do Chromium: branch `refs/branch-heads/8154`
> (Chrome 159, o mesmo do harness), caminhos citados por arquivo:linha.

## 1. Método e escopo

- **[E] Harness próprio, sem relay vivo:** Chrome for Testing `159.0.8154.59` headless, com
  `--user-data-dir` descartável em `/tmp/opencode/target-p1-limits/p1-11-harness/` e uma
  extensão MV3 *fake* local (`debugger`+`tabs`+`proxy`) que anexa `chrome.debugger` a uma aba
  `about:blank` e envia comandos por `chrome.debugger.sendCommand`. Cada execução sobe um Chrome
  novo, coleta os erros crus (`{"code":-32000,"message":"Not allowed"}` etc.) e mata o processo.
  Quatro execuções (batches 1–4); resultados centrais idênticos entre elas.
- **[C] Leitura do caminho de produção:** `browse-relay` (guardrails, `relay.debugger`,
  protocolo da extensão), o protocolo TS da extensão (`src/background/agent-relay/{commands,debugger}.ts`),
  `browse-cdp` (Raptor/browser-level CDP), `browse-page/src/emulate.rs` e os docs
  `ARCHITECTURE/INTEGRATION/SECURITY/TOOLS/ROADMAP`.
- **[C] Testes existentes insuficientes para esta pergunta:** o harness de relay
  (`rust/crates/browse-relay/src/tests.rs:222-277`) responde `{}` a qualquer CDP desconhecido na
  extensão fake, então ele valida roteamento/guardrails do relay, **não** o que o Chrome recusa.
  Os testes de contexto (`browse-cdp/tests/flank_hardening.rs:208`, `:285`) usam CDP
  browser-level direto (sem extensão), exatamente o caminho que o Raptor usa.
- **[E] Comandos e resultados exatos:** §3. Diff desta lane: `docs/rowser/CDP-LIMITS.md` (novo) +
  um teste de guardrail em `browse-relay` (§3.2). O harness fica fora do repo (diretório de
  target), não entra no diff.

## 2. O que o `chrome.debugger`/relay permite ou bloqueia (Chrome 159)

| Comando / objetivo | `chrome.debugger` [E] | Relay hoje [C] | Consequência para o Rowser |
|---|---|---|---|
| `Target.createBrowserContext` | **Not allowed** (-32000) | Nenhuma tool expõe CDP cru; guardrails não bloqueiam em aba normal; read-only recusa antes (`guardrails.rs:20-65,166-256`) | Contexto isolado **impossível** pelo caminho da extensão |
| `Target.disposeBrowserContext` | **Not allowed** (id real e inexistente) | idem | idem |
| `Target.getBrowserContexts` | **Not allowed** | — | Extensão não enumera contextos |
| `proxyServer`/`proxyBypassList` por contexto | Só existem como parâmetro de `createBrowserContext` → indisponível | `spawn_raptor` usa `--proxy-server`/`--proxy-bypass-list` por processo (`browse-cdp/src/browser.rs:80-84`) | Proxy por identidade **só** no Raptor (processo) |
| `Target.setProxy` | **`wasn't found`** (-32601): método não existe | — | Não é caminho válido |
| `Network.setProxy` | **`wasn't found`** (-32601): método não existe | — | Não é caminho válido |
| `chrome.proxy` (API de extensão) | `settings.get` OK; `set` OK no perfil descartável (browser-wide, não por contexto) | Não usado em `src/` nem em `rust/` | Nunca expor: mudaria o proxy do browser inteiro do operador |
| `Fetch.enable {handleAuthRequests:true}` | **OK** | `Fetch` só via driver de aba (CDP interno) | Auth de proxy fica inútil sem proxy por aba/contexto; 407 não foi reproduzido neste harness |
| `Page.startScreencast` | **OK** (aba precisa estar ativa/visível: headless em background só emitiu `Page.screencastVisibilityChanged{visible:false}`, 0 frames) | Stream atual usa captura/aba do operador | Screencast de aba em background **não** entrega frames |
| `Page.captureScreenshot` | OK em aba ativa; em aba background: `Not attached to an active page` | `handoff`/`hitl` usam captura na aba do operador | Idem: exige aba ativa/visível |
| `Input.dispatchMouseEvent` / `Input.insertText` | **OK** | Read-only recusa no relay (`guardrails.rs:183-185`) | Input de aba OK fora de read-only |
| `Page.*`, `Runtime.*`, `DOM.*`, `Accessibility.getFullAXTree`, `Network.*` (headers/cache/emulação), `Storage.getCookies` | **OK** (escopo da aba) | Usados pelas tools atuais | Percepção/ação atuais não são limitadas pelo Chrome |
| `Emulation.setTimezoneOverride` | **`Timezone override is only available to trusted clients`** | `emulate.rs:29-35` já recusa TZ/locale explicitamente | TZ **só** por Raptor (`--lang` + override?) — ver §5 |
| `Emulation.setLocaleOverride` | **`Locale override is only available to trusted clients`** | idem | idem |
| `Emulation.setDeviceMetricsOverride`, `setGeolocationOverride`, `setUserAgentOverride`, `setTouchEmulationEnabled`, `setFocusEmulationEnabled` | **OK** | Flank do Raptor aplica na sessão (`INTEGRATION.md:105-110`) | Viewport/UA/geo podem ser por aba, mas não dão isolamento |
| `Target.getTargets`, `Target.setDiscoverTargets` | **Not allowed** | Lista de leitura do relay inclui `Target.getTargets` (`guardrails.rs:23-27`), mas o Chrome recusa | Enumeração de alvos não existe no caminho da extensão |
| `Target.attachToTarget` | **Not allowed** | idem (`guardrails.rs:23`) | Sem sessão-filha explícita; relay usa `Target.setAutoAttach` |
| `Target.activateTarget` / `Target.exposeDevToolsProtocol` | **Not allowed** | — | Extensão não ativa/expõe outros alvos |
| `Target.setRemoteLocations` | `Cannot set remote locations from untrusted client` | — | idem |
| `Browser.*` (ex.: `Browser.getVersion`) | **`wasn't found`**: domínio Browser não existe na sessão da aba | `guardrails.rs` bloqueia `Browser.close/grantPermissions/...` por precaução | Defesa em profundidade, não limite real do Chrome |
| `Target.getTargetInfo` | **OK** (só o próprio alvo) | Usado em `tabs.rs:209,234,630,776,1039` | OK |
| `Target.setAutoAttach` | **OK**; nenhum evento `Target.attachedToTarget` observado ao abrir popup | Relay depende do evento (`observe.rs`), mas popups chegam por `tabs.opened` da extensão | Sessões-filhas/OOPIF pelo Chrome não confirmadas neste harness |
| `Target.createTarget` | **OK**: cria aba no contexto da aba anexada; `newWindow` OK; `browserContextId` existente OK; id inexistente → `Failed to find browser context with id ...` | Relay usa `tabs.create` da extensão (`commands.ts`), não `createTarget` | Não ajuda: só o contexto default do perfil |
| `Target.closeTarget` | **OK só para a própria aba anexada**; outro alvo → **Not allowed** | — | Não fecha abas de terceiros |
| Anexar por `targetId` (em vez de `tabId`) | **OK** para alvo de página; duplo attach → `Another debugger is already attached to the target with id ...` | Relay anexa por `tabId` | Não amplia domínios: `createBrowserContext` continua **Not allowed** |
| Duas abas ao mesmo tempo | **OK**, um `chrome.debugger` por aba; segundo attach na mesma aba → `Another debugger is already attached to the tab with id ...` | Relay mantém 1 attach por aba | Limite: 1 debugger por aba por extensão |

**Leitura da tabela:** o caminho da extensão é uma sessão CDP **de página/aba**. O Chromium só dá
`TargetHandler` em modo browser para cliente confiável; extensão (exceto a UI do Perfetto) não é
confiável, então o handler da aba é *auto-attach-only* — `createBrowserContext`, `getBrowserContexts`,
`disposeBrowserContext`, `getTargets`, `setDiscoverTargets`, `attachToTarget` e `activateTarget` são
recusados por desenho. Fontes: `content/browser/devtools/protocol/target_handler.h:37-49` (modos),
`target_handler.cc:1102` (`setDiscoverTargets`), `:1212` (`attachToTarget`), `:1316` (close só do
próprio alvo), `:1465` (`getTargets`), `:1545` (`createBrowserContext` exige `kBrowser`), `:1627`
(`getBrowserContexts`), `:1655` (`disposeBrowserContext`);
`content/browser/devtools/render_frame_devtools_agent_host.cc:479-492` (modo browser só se
`IsTrusted`); `chrome/browser/extensions/api/debugger/debugger_api.cc:290-296,1132` (só a extensão
Perfetto é "trusted").

## 3. Evidências e comandos

### 3.1 Harness medido [E]

Ambiente: Chrome for Testing `159.0.8154.59`, `--headless=new --no-sandbox`,
`--user-data-dir` novo, extensão MV3 própria; sem relay e sem perfil do operador.

```bash
# fora do repo (target dir), 4 execuções; relatório JSON por execução
python3 /tmp/opencode/target-p1-limits/p1-11-harness/run.py 60 > report1.json
```

Trechos crus (idênticos entre execuções):

```text
Target.createBrowserContext      {"code":-32000,"message":"Not allowed"}
Target.disposeBrowserContext     {"code":-32000,"message":"Not allowed"}
Target.getBrowserContexts        {"code":-32000,"message":"Not allowed"}
Target.getTargets                {"code":-32000,"message":"Not allowed"}
Target.setDiscoverTargets        {"code":-32000,"message":"Not allowed"}
Target.attachToTarget            {"code":-32000,"message":"Not allowed"}
Target.setProxy                  {"code":-32601,"message":"'Target.setProxy' wasn't found"}
Network.setProxy                 {"code":-32601,"message":"'Network.setProxy' wasn't found"}
Browser.getVersion               {"code":-32601,"message":"'Browser.getVersion' wasn't found"}
Emulation.setTimezoneOverride    {"code":-32000,"message":"Timezone override is only available to trusted clients"}
Emulation.setLocaleOverride      {"code":-32000,"message":"Locale override is only available to trusted clients"}
Target.createTarget              OK {"targetId":"..."}            # também com newWindow e browserContextId existente
Target.closeTarget (outra aba)   {"code":-32000,"message":"Not allowed"}
Target.closeTarget (própria aba) {"success":true}
Fetch.enable {handleAuthRequests:true}  OK
Page.startScreencast             OK  (0 frames em aba background; só visibilityChanged{visible:false})
Input.dispatchMouseEvent         OK
Input.insertText                 OK
chrome.debugger.getTargets()     lista 6 alvos (páginas + service workers); nenhum alvo "browser"
```

Caveats do harness: `about:blank`, headless, sem proxy real (407 não exercitado), sem OOPIF real;
`Page.captureScreenshot` de aba background falha por visibilidade, não por whitelist.

### 3.2 Teste de guardrail novo [E]

Adicionado em `rust/crates/browse-relay/src/guardrails.rs:308-330`
(`context_and_stream_commands_are_chrome_limited`). Ele fixa o lado do relay: em aba normal
`Target.createBrowserContext`/`disposeBrowserContext`/`createTarget`/`Fetch.enable`/
`Page.startScreencast`/`Input.dispatchMouseEvent` **não** são bloqueados pelo guardrail (o limite é
do Chrome, §2); em aba read-only os mesmos comandos (menos `createTarget`) são recusados; e
`Target.getTargetInfo` continua permitido em read-only.

```bash
cd /tmp/opencode/p1-limits/rust
CARGO_TARGET_DIR=/tmp/opencode/target-p1-limits cargo test -p browse-relay --lib guardrails::
# running 3 tests ... test result: ok. 3 passed; 0 failed; 214 filtered out
CARGO_TARGET_DIR=/tmp/opencode/target-p1-limits cargo clippy -p browse-relay --all-targets -- -D warnings
# exit 0 (Finished dev profile)
```

### 3.3 Por que os testes existentes não respondiam [C]

- `browse-relay/src/tests.rs` usa uma extensão fake que responde `{}` a qualquer método CDP
  (`tests.rs:222-277`), então um `Target.createBrowserContext` "passaria" no teste mesmo o Chrome
  recusando.
- `browse-cdp/tests/flank_hardening.rs:208,285` prova `createBrowserContext`/`disposeBrowserContext`
  no CDP **browser-level** (socket direto do Chrome), não via `chrome.debugger`; é o caminho do
  Raptor, não o da extensão.
- O protótipo da fase 1 (`ARCHITECTURE.md:107-114`) já listava "se `chrome.debugger`/relay do
  usuário expõe `Target.createBrowserContext` (tratar como limite provável)": esta spike fecha a
  pergunta com **não**.

## 4. Decisão: processo-por-Raptor, não `createBrowserContext` no relay

**[C] O que o código já faz:** `spawn_raptor` sobe **um Chromium headless por Raptor**
(`browse-cdp/src/browser.rs:62-92`: `--headless=new`, `--remote-debugging-port=0`,
`--user-data-dir` único, `--proxy-server`/`--proxy-bypass-list`, `--lang`) e registra um driver
`driver:cdp:<raptor_id>` no relay (`docs/rowser/INTEGRATION.md:94-101`). O Raptor **não** usa
`chrome.debugger` nem a extensão (`INTEGRATION.md:236-239`); as tools de aba falam CDP
browser-level e recebem sessões flat via `Target.attachToTarget`/`setAutoAttach` no socket do
próprio processo.

**[E] Por que não dá para trocar por contexto no relay:** `Target.createBrowserContext` e
`disposeBrowserContext` são **browser-target-only** e respondem `Not allowed` na sessão de aba do
`chrome.debugger` (Chrome 159, §2/§3); sem contexto novo, não existe `proxyServer` por Raptor,
não há isolamento de cookies/storage por contexto e a extensão não enumera/atacha alvos. O
`Target.createTarget` aceito não resolve: ele só cria aba no contexto default do perfil do
operador.

**[C] O que continua possível via extensão:** tudo que é da aba — `Page.*`, `Runtime.*`, `DOM.*`,
`Accessibility.*`, `Network.*` (headers/cache/emulação), `Storage.getCookies`, `Fetch` (auth),
screencast/input, `Target.getTargetInfo`, `Target.setAutoAttach`, `Target.createTarget` (contexto
default), `Target.closeTarget` da própria aba, `Emulation` de UA/viewport/geo/touch (sem TZ/locale).

**Só via Raptor (browser-level CDP):** contextos de browser e `proxyServer`/`proxyBypassList` por
contexto; `Target.getTargets`/`attachToTarget`/`activateTarget` e sessões filhas; TZ/locale
(`Emulation.setTimezoneOverride/setLocaleOverride` com cliente confiável); 407 de proxy
fim-a-fim com `Fetch`/`continueWithAuth`; isolamento real de processo e perfil; egress/proxy por
identidade (SOCKS5/auth); fechar alvos arbitrários.

**[P] Decisão para a fase 1:** manter a rota **processo-por-Raptor** (`launch_raptor`) e **não**
adicionar caminho `createBrowserContext` via extensão/relay. A flag
`OPENCODE_BROWSER_ROWSER_TOOLS` continua OFF por default; `spawn_raptor` deve falhar explícito
(`isolated_context_not_available`/erro equivalente) quando não houver Raptor isolável, nunca abrir
aba no perfil do usuário (`ROADMAP.md:65`).

## 5. Riscos e pendências para promoção (flag ON / fase 1)

- [P] **Proxy/egress ainda não provados publicamente nesta spike:** o harness não exercitou 407
  real nem egress público; isso é aceite do Raptor (browser-level), não da extensão. Pendente:
  provar HTTP/HTTPS CONNECT + 407, SOCKS5 auth, bypass e WebRTC/DNS leak no Raptor (Chrome real,
  worktree próprio), como já pedido em `ROADMAP.md:24` e `PHASE-HANDOFF.md` §1.
- [P] **TZ/locale:** não tentar pela extensão; o relay já recusa (`emulate.rs:29-35`) e o Chrome
  recusa com "trusted clients". No Raptor, TZ/locale entram no lançamento (`--lang` etc.);
  confirmar `Emulation.setTimezoneOverride/setLocaleOverride` no driver browser-level antes de
  prometer paridade de Flank.
- [P] **Screencast/stream:** `Page.startScreencast` só entrega frames com aba ativa/visível;
  headless em background = 0 frames. O stream do Flare/Raptor precisa de aba ativa ou de outro
  transporte (frame ack/crop já pesquisado em `stream-research.md`), não de screencast passivo de
  aba oculta.
- [P] **Sessões/abas:** 1 debugger por aba por extensão; sem `getTargets`/`attachToTarget` no
  caminho da extensão. Não construir features que dependam de enumerar/atachar alvos fora da aba;
  popups continuam por `tabs.opened` da extensão.
- [P] **Limpeza de guardrails:** `Target.getTargets`/`Target.attachToTarget` estão em
  `READ_ONLY_ALLOWED` (`guardrails.rs:23-27`) mas o Chrome os recusa via `chrome.debugger`; manter
  por ora (compatibilidade/histórico) e remover só em limpeza com teste, sem mudar comportamento.
- [P] **Reprodutibilidade:** o harness desta spike é descartável (fora do repo). Se a fase 1 quiser
  regressão contínua, adicionar um teste `#[ignore]`/env que sobe o próprio Chrome + extensão fake
  (nunca o browser do operador) — pendente, não incluído aqui para não tocar em CI/Chrome real.
- [P] **Sem segredo/PII:** nenhum valor de proxy/credencial foi usado; o doc cita apenas nomes de
  variáveis e erros do protocolo.
