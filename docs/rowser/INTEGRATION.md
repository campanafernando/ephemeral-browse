# Rowser — Integração das tools atrás de flag

> Fonte de verdade da integração parcial em `rowser-integration` (base dos docs:
> `int-docs` @ `efddb6c`, que inclui I1 driver CDP `1defce1`, I2 tools
> `8530ab0` e a correção `GuardedTabDriver`/`protocol_send` `efddb6c`).
> **Flag default OFF: a superfície padrão não muda.** Relay vivo, `opencode.json`,
> OpenBao e painel não foram tocados por esta integração. Sem promessa de E2E
> completa: ver §7 e §8.

## 1. Como habilitar

No **processo que monta a lista de tools** (relay/`local_tools`), antes de subir:

```bash
OPENCODE_BROWSER_ROWSER_TOOLS=1   # ou ROWSER_TOOLS=1
```

- Valores truthy (`rowse_enabled_from`, `browse-relay/src/rowse.rs:86-94`):
  `1|true|on|yes`, com trim, case-insensitive. Qualquer outro valor/ausência = OFF.
- OFF (default): `browse_relay::tools()` devolve exatamente as 6 tools do relay
  (`status, tabs, handoff, demonstrate, settings, lease`,
  `browse-relay/src/tools.rs:728-741`) → total padrão **35 tools MCP com Labs
  off / 36 registradas** (`pdf` Labs off; `execute` conforme superfície).
- ON: `tools()` anexa as 7 Rowser (§2). Registro explícito sem env:
  `browse_relay::rowse_tools()` (uso de testes/embedders).

Variáveis relacionadas (todas opcionais, nomes apenas — nunca valores em repo):

| Env | Efeito |
|---|---|
| `OPENCODE_BROWSER_ROWSER_TOOLS=1` / `ROWSER_TOOLS=1` | Liga as 7 tools Rowser. |
| `OPENCODE_BROWSER_CHROME` | Executável Chromium explícito do Raptor (ver §3). |
| `OPENCODE_BROWSER_CHROME_NO_SANDBOX` | Força `--no-sandbox` (também automático com euid 0). |
| `OPENCODE_BROWSER_IMPRINT_KEY` | Chave base64 de 32 bytes dos imprints (§4); sem ela, chave process-local aleatória. |
| `OPENCODE_BROWSER_TOOLS=plain\|execute\|all` | Superfície MCP (§6); independente da flag Rowser. |

## 2. Tools novas (7) + `navigate` existente em Raptor

Ordem de `rowse_tools()` (`rowse.rs:1406-1416`):
`spawn_raptor, destroy_raptor, ax_snapshot, imprint_save, imprint_clone, request_flare, vault_fill`.

| Tool | Args (resumo) | Retorno | Erros principais |
|---|---|---|---|
| `spawn_raptor` | `url?`, `id?` (slug), campos de `TabOptions` (`group`, `allowedOrigins`, `readOnly`, `keepOpen`, …), `flank?` | `{raptor_id, tab, url, title?, status:"ready", group?, flank?}` | id inválido/em uso; falha de launch/registro/primeira aba (Raptor encerrado, sem vazar processo) |
| `destroy_raptor` | `raptor_id?` **ou** `tab?` (um obrigatório) | `{destroyed:true, raptor_id, tab}` (`tab:null` sem aba) | nenhum dos dois; id/aba inexistente; não é aba Raptor |
| `ax_snapshot` | `tab!`, `mode?: compact\|aria\|ax`, `interactive?`, `find?`, `depth?`, `maxItems?`, `includeBounds?`, `maxTokens?` | texto compacto **ou** JSON (modo `ax`) | `tab` ausente; driver sem leitura AX; modo `aria` sem tool `snapshot` registrada |
| `imprint_save` | `tab?` **ou** `raptor_id?`, `name?`, `origins?` | `{imprint_id, name?, sha256, entries, bytes, encrypted:true, algorithm:"chacha20poly1305"}` | aba não-Raptor (extensão/perfil recusados); chave env inválida; falha de captura/cifra |
| `imprint_clone` | `imprint_id!`, `count?` (1..8, clamp), `flank?`, `url?` | `{imprint_id, raptor_ids:[…], tabs:[…]}` | id desconhecido (memória vazia/restart); decriptação/AAD/sha256; falha em qualquer clone derruba os clones da chamada |
| `request_flare` | `tab!`, `message?`, `timeoutSeconds?` (1..3600, default 600) | `{outcome}` — ver §5 | `tab` ausente; timeout fora da faixa; aba inutilizável |
| `vault_fill` | mesmos args de `fill_secret` (`tab!`, `secret_ref?`/`ref?`, `target_ref?`/`selector?`, `force?`, `timeout?`) | **idêntico** ao da `fill_secret` delegada | `fill_secret` não registrada no relay; erros herdados de `fill_secret` |

`flank` (compartilhado por `spawn_raptor`/`imprint_clone`): `{proxy?, proxyBypassList?,
timezone?, locale?, viewport?: {width,height}|[w,h], userAgent?}`. O proxy é
reportado só como `"configured"` — valor/userinfo nunca ecoam no retorno. Não há
`proxyRef: vault://` implementado (o contrato original previa; ver pendências).

### `navigate` (existente) numa aba Raptor

Não há tool nova de navegação: o `tab` retornado por `spawn_raptor` é uma aba
do relay como outra qualquer, e `navigate {tab, url, …}` opera nela pelas
tools de página existentes (driver `CdpTabDriver` do Raptor, §3). Idem para
`snapshot`, `click`, `fill_secret` etc. O que muda é só a origem da aba:
processo Chromium próprio do Raptor, não a extensão/perfil do operador.

### Mapeamento para as 9 tools-alvo (contrato em [`TOOLS.md`](TOOLS.md))

| Alvo | Estado na integração |
|---|---|
| `spawn_raptor` | Implementado (processo isolado por Raptor, §3) |
| `hunt` | **Não registrado** — sem scheduler/barreira; contrato mantido como alvo |
| `navigate` | Direto — tool existente, opera na aba Raptor |
| `ax_snapshot` | Implementado (`compact`/`aria`/`ax`) |
| `act` | **Não registrado** — seguem as tools granulares (`click`, `fill`, …) |
| `vault_fill` | Implementado como alias que delega a `fill_secret` (§5) |
| `request_flare` | Implementado via `handoff` atual (§5) |
| `imprint_save`/`imprint_clone` | Implementados, parciais (§4) |
| — `destroy_raptor` | Novo, fora das 9 originais; necessário ao ciclo de vida |

## 3. Arquitetura

```text
spawn_raptor ──► browse_cdp::browser::launch_raptor(flank)
                   └─ 1 processo Chromium headless por Raptor
                      (--headless=new --remote-debugging-port=0
                       --user-data-dir=<temp único por Raptor> …)
                      └─ RaptorDriver: WS browser-level, targets flat sessions
                   └─► relay.register_driver(driver, key="driver:cdp:<raptor_id>",
                                              name="Rowser Raptor", local=true)
                   └─► relay.create_tab_direct(entry, url, options, chosen=raptor_id)
                          └─ primeira aba direct do Raptor (id numérico + slug)
agente ──► qualquer tool com {tab} ──► CdpTabDriver dessa aba (protocol_send incluso)
```

- **Raptor = processo.** `launch_raptor` (`browse-cdp/src/browser.rs:63-108`)
  sobe um Chromium headless próprio (`--headless=new`, porta DevTools efêmera
  `0`, perfil temporário único, `kill_on_drop`). Não usa pool
  `Target.createBrowserContext` compartilhado nem a extensão `chrome.debugger`
  do operador (o protótipo da fase 1 provou contextos no mesmo processo; o
  driver integrado escolheu processo-por-Raptor). Um driver
  `driver:cdp:<raptor_id>` por Raptor no relay; abas direct existentes são o
  mecanismo de registro (nada novo no protocolo da extensão).
- **Executável:** `FlankConfig.executable` (não exposto no schema da tool) →
  `OPENCODE_BROWSER_CHROME` → `/tmp/opencode/chrome/chrome-linux64/chrome` →
  `PATH` (`google-chrome`, `chromium`, `chromium-browser`, `chrome`).
- **Flank na sessão da aba** (`apply_flank`, ao `attach`): timezone
  (`Emulation.setTimezoneOverride`), locale (`setLocaleOverride` + `--lang` +
  `acceptLanguage` no UA override — necessário para `navigator.language`),
  viewport (`setDeviceMetricsOverride`), userAgent (`setUserAgentOverride`).
  Proxy/bypass vão por linha de comando (`--proxy-server`,
  `--proxy-bypass-list`).
- **`TabDriver::protocol_send`:** leitura AX/DOM/Storage/Network/Runtime das
  tools Rowser. Para abas direct usa-se o driver cru (`raw_driver`); abas
  guardadas usam o `GuardedTabDriver`, que delega `protocol_send` desde
  `efddb6c` (`browse-core/src/driver.rs`). Métodos usados:
  `Accessibility.getFullAXTree`, `DOM.getBoxModel`/`DOM.getContentQuads`,
  `Storage.getCookies`/`Storage.setCookies` (fallback `Network.getAllCookies`),
  `Runtime.evaluate` (storage e `document.readyState`).
- **Cleanup:** falha pós-registro desconecta com quit; `destroy_raptor` chama
  `disconnect_driver(entry, quit=true)` → `Browser.close` (timeout 3 s), mata o
  processo e remove o perfil temporário (com retry). Falha de launch mata o
  processo e remove o perfil via guard.

### `ax_snapshot` (resumo verificável)

- `mode:compact` (default): linhas `- e12 button "Save" [disabled] @x,y WxH`
  (+ nota `(truncated: showing N of M nodes)`).
- `mode:ax`: JSON `{nodes:[{ref, backend_node_id, role, name, state, bounds?}],
  count, truncated}`.
- `mode:aria`: delega à tool `snapshot` registrada com `mode:"aria"`.
- Filtros: `ignored` fora; `interactive` (papéis acionáveis); `find`
  case-insensitive em role/name; `depth` via BFS por `childIds/nodeId`.
  Names truncados a 100 chars; budgets `maxItems` (default 200, clamp 1..1000)
  e `maxTokens` (default 2000, clamp 100..20000; heurística chars/4) com
  `truncated`. Bounds por nó mantido via `DOM.getBoxModel` (fallback
  `DOM.getContentQuads`), `includeBounds` default `true`.
- **Nunca emite `value`** de campo: o nó coletado nem carrega o valor
  (role/name/state/backend id/bounds apenas). `within`/`diff` do contrato
  original **não** estão no schema atual.

## 4. Imprint (cifrado, em memória)

- Captura (`imprint_save`, só aba direct Raptor): cookies via
  `Storage.getCookies` (fallback `Network.getAllCookies`), filtrados por
  `origins` quando dadas (match host-suffix); `localStorage`/`sessionStorage`
  da origem principal via `Runtime.evaluate`.
- Cifra: **ChaCha20-Poly1305**, nonce 12 bytes aleatório por save, AAD
  `{imprint_id}|{origin}|1` (primeira origem salva, origem principal ou
  `"multi"`), `sha256` hex sobre o ciphertext. Envelope JSON
  `{version:1, imprint_id, name?, created_at, origins, entries, bytes, sha256,
  aad, ciphertext, nonce}` — só ciphertext em repouso; plaintext existe só em
  memória entre captura/decifra e é zerado após o uso.
- Chave (32 bytes): env `OPENCODE_BROWSER_IMPRINT_KEY` (base64; erro sem vazar
  valor se não decodificar para 32 bytes) **ou** chave aleatória process-local
  (perdida no restart — os envelopes também são process-local).
- Store: `Mutex<HashMap<imprint_id, envelope>>` **em memória do processo**.
  Restart perde imprints e clones; não há persistência em disco nesta entrega.
- Decifra fail-closed: versão ≠1, `sha256` divergente, nonce/AAD/ciphertext
  adulterados ou chave errada → erro, sem estado.
- Clone (`imprint_clone`): por clone, novo processo/perfil; cookies via
  `Storage.setCookies` **antes** de navegar; navega para `url` ou para a
  primeira origem salva; espera `readyState==complete` (~10 s); restaura
  storage via `Runtime.evaluate` (pares injetados como JSON, sem splice de
  string); verificação pós-restore best-effort. Falha em qualquer clone
  encerra todos os clones spawnados na chamada.
- Fora do escopo atual: **IndexedDB não é capturado** (só cookies + storage);
  AAD usa uma origem por envelope.

## 5. Flare e Vault

### `request_flare` → handoff atual + token interno

- A pausa visível é o `handoff` do relay por aba (card + Continue; irmãos não
  param). Sem relay: `ctx.browser.handoff`.
- Mapeamento de outcome: `continued→resumed`, `timeout→timeout`,
  `closed|cancelled→cancelled` (desconhecido também `cancelled`). Retorno só
  `{outcome}` — sem `resolvedAt` do contrato original.
- Cada chamada cunha **um token interno** da crate `rowser-flare`
  (`FlareIssuer`/`FlareVerifier`, HMAC-SHA256, bind raptor/tab/origin, TTL
  `clamp(timeout, 1..300s)`, chave `FlareKey` process-local) e o verifica na
  hora. Token **nunca é retornado nem logado**; falha de mint é best-effort
  (não derruba a chamada). O ator de pausa por Raptor da crate
  (`rowser-flare::pause`) **não** está wired — quem pausa é o handoff do relay.
  Transporte WebRTC/QUIC/stream: deferido, não implementado.

### `vault_fill` delega `fill_secret`; `rowser-vault` como lib

- `vault_fill` procura a tool `fill_secret` registrada no relay e chama com
  contexto/args intactos: mesma resolução cega `vault://`, mesmas guardas e
  mesma saída (`[hidden: N characters]`). Sem `fill_secret` registrada → erro
  claro. Nenhum caminho novo de segredo.
- `rowser-vault` (`SecretValue` zeroizado no drop, sem
  `Display`/`Serialize`; TOTP RFC 6238/4226 com relógio injetado) entrou como
  dependência do `browse-relay`. Helper atual:
  `rowse_totp_code_at(secret, time_unix)` — **interno**: o preenchimento TOTP
  **não** está wired no schema/saída do `vault_fill` (nenhum código TOTP sai
  destas tools).

## 6. Contagem e superfícies MCP

| Flag | Relay (`tools()`) | Total registrado | Labs off |
|---|---|---|---|
| OFF (default) | 6 | 36 | **35** |
| ON | 13 (6 + 7 Rowser) | 43 | 42 (derivado) |

Superfícies (`browse-relay/src/surface.rs`): `plain` = tudo menos `execute`
(OpenCode default — inclui os nomes Rowser com a flag ON); `all` = tudo;
`execute` = lista fixa (`execute, status, tabs, lease, job_status,
job_cancel`) — nomes Rowser **não** são listados nessa superfície. O mapa
interno de tools do `execute` é montado a partir das demais tools do processo,
mas tratá-lo como superfície Rowser pública não foi provado em E2E nesta
entrega; não contar com isso sem teste.

## 7. Gates / testes (evidência dos relatórios de integração)

Rodar de `rust/` (variáveis de ambiente de build conforme cada relatório):

| Comando | Resultado relatado |
|---|---|
| `cargo test -p browse-relay --test rowse_tools --locked -- --test-threads=1` | 12 passed — fakes `Browser`/`TabDriver`, sem Chrome |
| `cargo test -p browse-cdp --test raptor --locked -- --test-threads=1` | 6 passed — Chrome real, nível driver (launch/navigate/AX/isolamento/flank/proxy/quit) |
| `cargo test -p browse-relay --lib --locked` | 215 passed, 1 ignored |
| `cargo test -p browse-cdp --lib --locked` | 27 passed |
| `cargo clippy -p browse-relay --all-targets --locked -- -D warnings` / `-p browse-cdp …` | limpo |
| `cargo test -p rowser-vault --locked -- --test-threads=1` | 12 unit + 6 integração (vetores RFC 6238) |
| `cargo test -p rowser-flare --locked -- --test-threads=1` | 25 passed (token + pausa, protótipo da fase 4) |
| `cargo check -p rowser --locked` | ok (confere `local_tools` com a flag no build) |

**E2E futura (não executada como cadeia completa):** relay real + flag ON +
Chrome real via MCP — `spawn_raptor → navigate → ax_snapshot → imprint_save →
imprint_clone → destroy_raptor`. Hoje as provas são em duas metades
(driver com Chrome real; tools com fakes), não a cadeia via relay.

## 8. Limitações e pendências honestas

- **Sem pool multi-contexto compartilhado:** um processo Chromium por Raptor.
  `Target.createBrowserContext` foi provado em protótipo (fase 1), não usado
  no driver integrado. Sem scheduler/`hunt`/barreira; `act` não registrado.
- **Sem extensão para Raptor:** o Raptor não usa `chrome.debugger`/extensão;
  é CDP direto do processo próprio (WS local do endpoint DevTools impresso
  pelo Chromium; sem TLS neste canal).
- **Imprint em memória:** envelopes e chave process-local morrem no restart
  (com env key a chave sobrevive, o envelope não); **sem IndexedDB**;
  verificação de clone best-effort; sessão/storage só na origem restaurada.
- **OOPIF/Flank:** a emulação de Flank é aplicada só à sessão-base da aba;
  filhos OOPIF/workers têm eventos roteados, mas não recebem a emulação — e
  `ax_snapshot` lê a sessão principal (conteúdo OOPIF pode ficar fora, como no
  protótipo da fase 3).
- **Proxy:** só `--proxy-server`/`--proxy-bypass-list` por processo. Sem auth
  407 via `Fetch` no driver (provada só no protótipo da fase 1), sem PAC, sem
  `proxyRef` do vault, SOCKS sem hardening/teste dedicado. Hardening de
  proxy auth/SOCKS = lane separada se/quando for integrada.
- **Flare:** WebRTC/QUIC/stream deferidos; token interno é best-effort por
  chamada (cunhado e verificado na mesma chamada, nunca sai do processo — o
  replay cache do wiring atual não é compartilhado entre chamadas/processos);
  ator de pausa da crate não wired.
- **TOTP:** crate + helper prontos/testados; fill TOTP não wired (schema/
  resolver pendentes). Replay cache em memória, não durável.
- **`P0 execute` continua aberto:** `execute`/`page.evaluate` não consultam o
  registry de segredo preenchido (ver [`SECURITY.md`](SECURITY.md)); nada da
  integração muda isso. Registry/capability seguem default off como antes.
- `TabOptions` do Raptor: o driver ignora opções na abertura (group/readOnly/
  keepOpen são política acima do driver, no relay); attach duplo à mesma aba
  não testado.
