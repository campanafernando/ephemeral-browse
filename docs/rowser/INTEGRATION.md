# Rowser — Integração das tools atrás de flag

> Fonte de verdade da integração em `rowser-integration` @ `82efabb` (2026-12-15):
> driver CDP browser-level de Raptor (`1defce1`), tools Rowser no relay (`8530ab0`),
> `GuardedTabDriver`/`protocol_send` (`efddb6c`), Flank hardening (`401b889`),
> E2E real Chrome + fix do `ax_snapshot` (`2099625`, `c523906`), `vault_totp` (`27b14f6`),
> guarda do `execute` vs registry de segredo P0-R3 (`8c63bdb`), crates `rowser-raptor`
> (`571385d`) e `rowser-pack` (`1cce7ff`), spike de limites CDP P1-11 (`a145376`),
> `launch_raptor` tipado + Flank geolocation P1-08/P1-10 (`38f9559`), tool `act` P3-07
> (`0704832`) + lease gate (`48805e8`) e soak curto/failpoints P1-12 (`84c6133`).
> Sobre essa base entraram ainda: P0-R4 core (`8d88f86`, merge `0e3ce14`), tool `hunt`
> P1-09 (`26b1b09`, merge `606c540`), P2-06/P2-04 (`c7cd575`, merge `467b61a`),
> P5-02/04/05 (`2b6cc8f`, merge `9584d49`), pesquisa consolidada (`ec84683`),
> backpressure RA-STREAM (`f4312f1`, merge `6ffbb2e`), baseline P6-01 (`e87932d`,
> merge `4026300`) e o merge do `rowser-stream` (P0 `1abf27f` + evolução P1 `86833c0`)
> com a tool `human_control` do relay (`659309c`, merge final `3cc43c1`).
> **Gap-wave @ `4269f50`:** 100 browser-contexts browser-level no Raptor
> (`ace2d10`/`ed61bfb`, `RaptorDriver::send_browser_command` + `browser_context_lifecycle`),
> kill+supervisor em teste único (`dd41727`/`43f62ba`, arg `supervise` do `hunt`),
> RA-STREAM-05 parcial + RA-STREAM-07 aplicado (`1f7f178`/`d591169`, `StreamMetrics`) e
> egresso via tool medido ([`EGRESS-MEASUREMENTS.md`](EGRESS-MEASUREMENTS.md), `4287ddc`/`4269f50`;
> 407 autenticado via tool **não suportado**, à época).
> **Atualização @ `eee9661`:** `p1-proxy-auth` (`a373bc7`, merge `cab3b7c`) fecha o 407 via
> tool (HTTP+CONNECT, `flank.proxyRef`+`Fetch` pump); `la-p0` (`c00ac0f`, merge `eee9661`)
> aplica `outputSchema` dos 3 tools e mede contagens `tools/list` reais (OFF 35/36,
> ON 46/47, superfície `all`). research2 em `d431b99`.
> **Close Fase 1 @ `9bef366`:** soak 1 h medido (485524 hunts/3884192 tasks, RSS
> 5500→5108 kB slope -0,1 kB/s, fds/threads flat, zumbis 0; 7 passed EXIT:0);
> workspace test8 EXIT 0 **1094 passed/0 failed/2 ignored**; critérios §12 medidos
> atendidos tecnicamente (ressalvas de aceite no `ROADMAP.md` §12).
> **Flag default OFF: a superfície padrão não muda.** Relay vivo,
> `opencode.json`, OpenBao e painel não foram tocados por esta integração. E2E real
> executado: ver §7.
>
> **Atualização Fase 6 (2026-12-15, Wave 1 @ `b6398f3`):** nenhuma tool nova e
> nenhuma mudança nesta integração — `rowser-engine` é crate de fronteira
> (`trait Engine` + `CdpEngine`) **não ligado** ao relay nem às tools (default
> `Cdp`, fases 1–5 sem `cxx`); o scaffold `engine/**` é standalone. Contagens
> **35/36 OFF e 46/47 ON intactas** por construção (re-medição é do gate final
> da fase). P6-03 registrado por diretiva do operador; §12-6 não fechado —
> consolidação em [`P6-ENGINE.md`](P6-ENGINE.md).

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
- ON: `browse_relay::tools()` anexa as 10 Rowser do relay (6+10=16) e
  `browse::relay::local_tools()` anexa a `vault_totp` da página (§2) — 11 tools
  Rowser no total. Registro explícito sem env: `browse_relay::rowse_tools()` /
  `browse_page::rowse_tools()` (uso de testes/embedders).

Variáveis relacionadas (todas opcionais, nomes apenas — nunca valores em repo):

| Env | Efeito |
|---|---|
| `OPENCODE_BROWSER_ROWSER_TOOLS=1` / `ROWSER_TOOLS=1` | Liga as 11 tools Rowser (10 do relay, incluindo `hunt` e `human_control`, + `vault_totp` da página). |
| `OPENCODE_BROWSER_CHROME` | Executável Chromium explícito do Raptor (ver §3). |
| `OPENCODE_BROWSER_CHROME_NO_SANDBOX` | Força `--no-sandbox` (também automático com euid 0). |
| `OPENCODE_BROWSER_IMPRINT_KEY` | Chave base64 de 32 bytes dos imprints (§4); sem ela, chave process-local aleatória. |
| `OPENCODE_BROWSER_TOOLS=plain\|execute\|all` | Superfície MCP (§6); independente da flag Rowser. |

## 2. Tools novas (10 do relay) + `vault_totp` + `navigate` existente em Raptor

Ordem de `rowse_tools()` (`browse-relay/src/rowse.rs`, conferida no código):
`spawn_raptor, destroy_raptor, ax_snapshot, act, imprint_save, imprint_clone, request_flare, vault_fill, hunt, human_control`
(`act` desde P3-07, `0704832`; `hunt` desde P1-09, `26b1b09`; `human_control` na integração
do `rowser-stream` @ `3cc43c1`);
`browse_page::rowse_tools()` (`browse-page/src/rowse.rs:53-55`) adiciona
`vault_totp`.

| Tool | Args (resumo) | Retorno | Erros principais |
|---|---|---|---|
| `spawn_raptor` | `url?`, `id?` (slug), campos de `TabOptions` (`group`, `allowedOrigins`, `readOnly`, `keepOpen`, …), `flank?` | `{raptor_id, tab, url, title?, status:"ready", group?, flank?}` | id inválido/em uso; `isolated_context_not_available` (erro tipado, sem fallback p/ perfil do usuário); falha de launch/registro/primeira aba (Raptor encerrado, sem vazar processo/perfil) |
| `destroy_raptor` | `raptor_id?` **ou** `tab?` (um obrigatório) | `{destroyed:true, raptor_id, tab}` (`tab:null` sem aba) | nenhum dos dois; id/aba inexistente; não é aba Raptor |
| `ax_snapshot` | `tab!`, `mode?: compact\|aria\|ax`, `interactive?`, `find?`, `depth?`, `maxItems?`, `includeBounds?`, `maxTokens?` | texto compacto **ou** JSON (modo `ax`); `outputSchema` (LA-P0-01) descreve o objeto `ax` — `compact`/`aria` texto sem `structuredContent`, sem erro | `tab` ausente; driver sem leitura AX; modo `aria` sem tool `snapshot` registrada |
| `act` | `tab!`, `action!`, alvo por `ref` (`eN`) e/ou `backend_node_id` (sem `selector`/`x`/`y`/JS/`secret_ref`) | `{ok, action, target, backend_node_id, ref?, aftermath, …}` — texto digitado nunca ecoado | ref desconhecida/stale (nó removido/navegação aposenta o cache), mismatch ref×backend, alvo inválido, read-only/lease |
| `imprint_save` | `tab?` **ou** `raptor_id?`, `name?`, `origins?` | `{imprint_id, name?, sha256, entries, bytes, encrypted:true, algorithm:"chacha20poly1305"}` | aba não-Raptor (extensão/perfil recusados); chave env inválida; falha de captura/cifra |
| `imprint_clone` | `imprint_id!`, `count?` (1..8, clamp), `flank?`, `url?` | `{imprint_id, raptor_ids:[…], tabs:[…]}` | id desconhecido (memória vazia/restart); decriptação/AAD/sha256; falha em qualquer clone derruba os clones da chamada |
| `request_flare` | `tab!`, `message?`, `timeoutSeconds?` (1..3600, default 600) | `{outcome}` — ver §5 | `tab` ausente; timeout fora da faixa; aba inutilizável |
| `vault_fill` | mesmos args de `fill_secret` (`tab!`, `secret_ref?`/`ref?`, `target_ref?`/`selector?`, `force?`, `timeout?`) | **idêntico** ao da `fill_secret` delegada; `outputSchema` espelha `fill_secret` (LA-P0-01) | `fill_secret` não registrada no relay; erros herdados de `fill_secret` |
| `vault_totp` | mesmos args de `fill_secret` | `{ref, target, filled:"[hidden: 6 characters]"}` | seed não-base32/vazia/&lt;128 bits (erro genérico, nada preenchido); `tab`/alvo ausente; erros herdados de `fill_secret` |
| `hunt` | `tasks!` (1..8; cada uma só `id?`/`url?`/`flank?`), `concurrency?` (1..8, default 1), `mode?` (`collectAll` default \| `failFast`), `timeoutSeconds?` (1..3600, default 120), `barrier?` (default `true`; exige `concurrency >= tasks`), `flank?` global, `supervise?` (bool, default `true`; só `CollectAll`) | `{hunt_id, status, mode, concurrency, barrier, supervise, replacements, replacementAttempts, results:[{id, raptor_id, tab?, ok, outcome, error, url?, title?, flank?, replaced?, previous_raptor_id?, previous_error?, durationMs}], durationMs}` — parciais com `ok:false` são dado, não erro da tool; reposição só de `Failed/driver_lost` ≤1× com deadline restante | campo/`eval`/`script`/`steps`/`expression` ou URL `javascript:`/`data:`/com credencial/`vault://` (recusado na validação, antes de spawnar); id em uso; timeout/fail-fast cancelam e destroem os Raptors da chamada; `FailFast` nunca repõe, URL recusada não retenta |
| `human_control` | `action!` (`request\|take_over\|release\|status`), `tab?`, `challenge_id?`, `raptor_id?`/`origin?` (só conferência), `challenge_kind?`, `timeoutSeconds?` (1..300), `region?` | metadata do lease (schema frouxo LA-P0-01, sem `required`, token nunca tem campo) — ver §2 `{challenge_id, state, raptor_id, tab_id, origin, expires_unix, ws_url, view, crop?, agent_paused, token_delivery:"out_of_band"}`; `status` inclui audit | aba não-Raptor/extensão/perfil; `raptor_id`/`origin` divergentes da aba; sem aba Raptor navegada; lease já ativo (`busy`); challenge inexistente/terminal |

`flank` (compartilhado por `spawn_raptor`/`imprint_clone`/`hunt`): `{proxy?, proxyRef?, proxyBypassList?,
timezone?, locale?, viewport?: {width,height}|[w,h], userAgent?, geolocation?: {latitude, longitude, accuracy?}}`.
`geolocation` valida lat −90..=90, lon −180..=180, accuracy ≥0 (default 50) e é
reportada publicamente no `flank` de retorno (não é segredo). O proxy é
reportado só como `"configured"` — valor/userinfo/`proxyRef` nunca ecoam no retorno.
**`flank.proxyRef`** (schema opcional, `vault://…`): exige `flank.proxy` sem userinfo;
resolvido pelo secret resolver antes de qualquer launch com binding a
`https://proxy.invalid` (o resolver real deve vincular o ref a essa origem;
capability-mint falha fechado nesse caminho); formatos `username:password` ou JSON
`{username,password}`; valor zeroizado, `Debug` redigido, nunca em argv/URL/log.
Credencial inline (`flank.username`/`flank.password`) é recusada sem ecoar valor.
O `RaptorDriver` arma `Fetch.enable{handleAuthRequests:true}` pré-navigate e um pump
dedicado responde `Fetch.authRequired` (`source=Proxy`→`continueWithAuth`;
origem→`Default`) e `Fetch.requestPaused`→`continueRequest`.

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
| `hunt` | Implementado atrás de flag (P1-09, `26b1b09`): valida tudo antes de spawnar, sem `eval`/JS/`steps`; cada task só spawna o Raptor, abre `url` e reporta url/title; cleanup destrói os Raptors da chamada (§3) |
| `navigate` | Direto — tool existente, opera na aba Raptor |
| `ax_snapshot` | Implementado (`compact`/`aria`/`ax`) |
| `act` | Implementado atrás de flag, por `ref`/backendNodeId (§3) |
| `vault_fill` | Implementado como alias que delega a `fill_secret` (§5) |
| `request_flare` | Implementado via `handoff` atual (§5) |
| `imprint_save`/`imprint_clone` | Implementados, parciais (§4) |
| — `destroy_raptor` | Novo, fora das 9 originais; necessário ao ciclo de vida |
| — `vault_totp` | Novo, fora das 9 originais; fill TOTP RFC 6238 com a resolução cega do `fill_secret` (§5) |
| — `human_control` | Novo, fora das 9 originais; takeover nativo do Raptor (`rowser-stream`) atrás da flag (§5) |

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

- **Raptor = processo.** `launch_raptor` (`browse-cdp/src/browser.rs:118-127`,
  retornando o erro tipado `IsolatedContextUnavailable`/`isolated_context_not_available`)
  sobe um Chromium headless próprio (`--headless=new`, porta DevTools efêmera
  `0`, perfil temporário único criado atomicamente com `chmod 0700`,
  `kill_on_drop`, endpoint exigido loopback). Qualquer falha de launch vira esse
  erro — **nunca** há fallback para o perfil/extensão do usuário, nenhuma aba é
  aberta e o perfil é removido na hora; o erro não carrega o proxy/credenciais.
  Não usa pool `Target.createBrowserContext` compartilhado nem a extensão
  `chrome.debugger` do operador: P1-11 mediu que a sessão de aba da extensão
  (Chrome 159) recusa comandos browser-level (`Target.createBrowserContext` etc.
  → `Not allowed`) e TZ/locale (`only available to trusted clients`) — decisão
  registrada em [`CDP-LIMITS.md`](CDP-LIMITS.md), que mantém processo-por-Raptor.
  Um driver
  `driver:cdp:<raptor_id>` por Raptor no relay; abas direct existentes são o
  mecanismo de registro (nada novo no protocolo da extensão).
- **Executável:** `FlankConfig.executable` (não exposto no schema da tool) →
  `OPENCODE_BROWSER_CHROME` → `/tmp/opencode/chrome/chrome-linux64/chrome` →
  `PATH` (`google-chrome`, `chromium`, `chromium-browser`, `chrome`).
- **Flank na sessão da aba** (`apply_flank`, ao `attach`): timezone
  (`Emulation.setTimezoneOverride`), locale (`setLocaleOverride` + `--lang` +
  `acceptLanguage` no UA override — necessário para `navigator.language`),
  viewport (`setDeviceMetricsOverride`), userAgent (`setUserAgentOverride`),
  geolocalização (`Browser.grantPermissions {["geolocation"]}` — browser-level,
  seguro porque o processo é dedicado àquele Raptor — +
  `Emulation.setGeolocationOverride` na sessão; sem `geolocation` no Flank,
  nenhum grant e `permissions.state == "prompt"`). Proxy/bypass por linha de
  comando (`--proxy-server`, `--proxy-bypass-list`). Testes Chrome real:
  `browse-cdp/tests/raptor_flank.rs` (4), `browse-relay/tests/spawn_raptor.rs` (4)
  e `rowse_e2e` (com `geolocation`).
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
  processo e remove o perfil via guard (criação atômica + `chmod 0700`).

### Crates `rowser-raptor` (P1-06) e `rowser-pack` (P1-07/P1-13/P1-12)

Crates de biblioteca no workspace (`rust/crates/rowser-raptor/`, `rust/crates/rowser-pack/`):
são a fundação do `hunt` (P1-09, tool registrada atrás da flag sobre elas — §2/§3);
o `spawn_raptor` isolado continua usando `launch_raptor` direto.

- `rowser-raptor` (`571385d`): ator por Raptor — estados
  `Ready/Busy/PausedForHuman/Failed/Closed`, canais `mpsc` limitados + `oneshot`
  por comando, token de cancelamento próprio pai→filho (sem `Mutex`; sem watcher
  spawnado), pause/resume só daquele Raptor, `Failed{TaskFailed|DriverLost|Panicked}`
  com reposição via `attach`, shutdown gracioso idempotente. Snapshot serializável
  **sem** mensagem de executor (só ids/estado). 5 unit + 16 integração.
- `rowser-pack` (`1cce7ff`): `PackLimits {max_raptors, max_contexts, max_cdp_inflight}`
  com semáforos separados e permits RAII (liberam em drop/erro/pânico); `PackScheduler`
  sobre `JoinSet` (máx `concurrency` em voo, ordem raptor→contexto→CDP sem deadlock);
  `Hunt::validate` **antes** de disparar (ids vazios/duplicados, concurrency 0 ou
  acima do cap, timeout 0 → erro, zero side-effect); modos `CollectAll` (parciais
  `ok:false`) e `FailFast` (cancela irmãos, não spawna além); timeout global cancela
  e drena sem órfão. Telemetria metadata-only (P1-13): só ids Swarm
  (`hunt/raptor/browser_context/target/task`), outcome e duração — sem campo de texto
  livre, logo valor de página/segredo não tem como vazar por construção. 15 unit + 12
  integração; p95 medido de barrier de 8 (fake, sem Chrome): ~0,9–1,2 ms ≪ 50 ms.
- P1-12 (`84c6133`, atrás da feature `fail`, zero dep nova): soak curto default 3 s
  + **300 s medido** (`SOAK_SECONDS=300`: 39.538 hunts/316.304 tasks, RSS 5544→5732 kB
  +188 kB slope 0,63 kB/s, fds 10→10, threads 6→6, zumbis 0, permits 0; baseline 30 s);
  `SOAK_FULL=1` = 1 h **medido/fechado** (485524 hunts/3884192 tasks, RSS 5500→5108 kB
  slope -0,1 kB/s allowed +8192, fds 10→10, threads 6→6, zumbis 0; 7 passed/3601,68s EXIT:0,
  `p1-soak-ext-3600s.log`); supervisor `driver_lost`→`Failed`→Raptor novo em
  `CollectAll` (`FailFast` nunca repõe); 100 targets create/dispose com `getTargets`
  3→3 e fds 13→13 (`browse-cdp/tests/context_lifecycle.rs`, segue válido); kill de Chrome real →
  driver falha sem zumbi/perfil e relaunch substituto funciona.
- Gap-wave P1-12 (`dd41727`): `hunt_kill_supervisor` mata o PID Chrome mid-Hunt num
  hunt real → probe `driver_lost` (frames bounded/closed) → `Failed/driver_lost` →
  supervisor do `HuntTool` em `CollectAll` repõe ≤1× com deadline restante e novo
  `raptor_id`; irmã segue; cleanup 0 processos/perfis. Limites: irmã sequencial
  (`concurrency:1`, PID inequívoco em `/proc`), reposição pós-drain, kill no launch
  classifica `failed` sem retry.
- Gap-wave P1-02 (`ace2d10`): `RaptorDriver::send_browser_command` (CDP browser-level
  cru na conexão do próprio Raptor; interno de driver/teste, **não** é tool MCP) +
  `browse-cdp/tests/browser_context_lifecycle.rs`: 100 browser-context create/dispose
  512 ms, `getBrowserContexts` 0→0, `getTargets` 3→3, fds 13→13, `disposeOnDetach`
  ciclo 0; 2 contexts isolam cookies/localStorage. Relay/extensão segue sem
  `createBrowserContext` ([`CDP-LIMITS.md`](CDP-LIMITS.md)); processo-por-Raptor permanece.

### `hunt` (P1-09, `26b1b09`; merge `606c540`)

- Contrato v1 mínimo e sem JS: cada task só tem `id?` (slug, gerado `t1`… quando omitido),
  `url?` (http/https ou `about:blank`; `javascript:`/`data:`/URL com credencial/`vault://`
  recusados) e `flank?` (mesclado sobre o `flank` global). Campos `eval`/`script`/`steps`/
  `expression` — e qualquer campo fora de `tasks/concurrency/mode/timeoutSeconds/barrier/flank`
  — são recusados na validação.
- **Validação antes de spawnar:** tasks 1..8 (`MAX_HUNT_TASKS=8`), `concurrency` 1..8
  (default 1), `mode` `collectAll` (default) ou `failFast`, `timeoutSeconds` 1..3600
  (default 120), `barrier` default `true` exigindo `concurrency >= tasks`, ids/flanks/URLs.
  Inválido → erro antes de existir qualquer Raptor/processo/aba.
- Execução sobre `rowser-pack`/`rowser-raptor` (limites RAII; semáforos raptors/contextos/CDP):
  cada task spawna seu Raptor isolado, abre a `url`, lê url/title e **destrói o Raptor ao
  terminar**; `collectAll` devolve parciais `ok:false` por task, `failFast` cancela irmãos e
  não spawna mais, timeout global cancela e drena. Cleanup remove Raptors da chamada em
  erro/falha/abort. Retorno `{hunt_id, status, mode, concurrency, barrier, results, durationMs}`
  (o `tab`/`raptor_id` de cada resultado já não existe ao voltar).
- Limite honesto: hunt v1 **não** executa `steps` de tools nem percepção/ação dentro da task —
  é spawn+url+title por Raptor. Quem precisa agir usa as tools granulares na aba retornada
  por `spawn_raptor` (ou encadeia fora do hunt).

### `act` (P3-07, `0704832`; lease `48805e8`)

- Alvo só por `ref` (`eN` do `ax_snapshot` compact/ax, com cache por aba
  `ref -> (backend_node_id, role)`) e/ou `backend_node_id`; se os dois vierem,
  precisam concordar. **Sem** CSS derivado de nome/id/texto da página, sem
  `selector`, sem coordenadas soltas, sem JS arbitrário, sem `secret_ref`.
- Toda chamada recheca `DOM.describeNode {backendNodeId}` antes de agir (TOCTOU):
  erro, id divergente ou `nodeType != 1` → stale/detached, nada despachado. Novo
  snapshot substitui o cache; navegação aposenta as refs.
- Ações: `click`/`dblclick` (botão, count, modifiers, `force`), `fill`/`setValue`,
  `type`, `press`/`key`, `hover`, `select`, `scroll`/`scrollIntoView`, `focus` —
  validação antes de qualquer dispatch; texto digitado **nunca ecoado** (só
  contagens) e nenhum registro no secret registry da aba. `act`, `vault_fill` e
  `vault_totp` estão em `LEASE_WRITE_TOOLS` (`browse-relay/src/tools.rs:372`, `48805e8`).
- Limitações: frame principal apenas (nós OOPIF podem falhar no resolve), refs `aria`
  (`a5`) não resolvem, sem hit-test de cobertura, sem `upload`/`drag`/`dialog` no `act`.
  Evidência: `rowse_tools` 18 (contém os testes `act_*` fake) + `rowse_act_e2e` 1 (Chrome real).

### `ax_snapshot` (resumo verificável)

- `mode:compact` (default): linhas `- e12 button "Save" [disabled] @x,y WxH`
  (+ nota `(truncated: showing N of M nodes)`).
- `mode:ax`: JSON `{nodes:[{ref, backend_node_id, role, name, state, bounds?}],
  count, truncated}`.
- `mode:aria`: delega à tool `snapshot` registrada com `mode:"aria"`.
- Filtros: `ignored` fora; `interactive` (papéis acionáveis); `find`
  case-insensitive em role/name; `depth` via BFS por `childIds/nodeId`.
  Names truncados a 100 chars; budgets `maxItems` (default 200, clamp 1..1000)
  e `maxTokens` (default 2000, clamp 100..20000; `maxTokens*4` heurística declarada —
  LA-P0-03 **medido** na Fase 3 com alvo provisório `o200k`/GPT-4o; erro AX 42,88% →
  LA-P1-03 disparado; ver [`PERCEPTION-TOKENS.md`](PERCEPTION-TOKENS.md)) com
  `truncated`. Bounds por nó mantido via `DOM.getBoxModel` (fallback
  `DOM.getContentQuads`), `includeBounds` default `true`.
- **Nunca emite `value`** de campo: o nó coletado nem carrega o valor
  (role/name/state/backend id/bounds apenas), e os descendentes textuais
  (`StaticText`/`InlineTextBox`) sob papéis que carregam valor (`textbox`,
  `searchbox`, `combobox`, `spinbutton`, `slider`) são descartados — o Chrome
  espelha o valor do input neles (`ax_value_text_nodes`,
  `rowse.rs:551-582`). `nodeId`/`childIds` chegam como string do Chrome e são
  parseados (`ax_id`, `rowse.rs:509-515`). `within`/`diff` do contrato
  original **não** estão no schema atual.

## 4. Imprint (cifrado; store atômico 0600 quando há chave estável — P2-06)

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
- Store (P2-06, `c7cd575`): com `OPENCODE_BROWSER_IMPRINT_KEY` (base64/32B) definida,
  persiste em disco **atômico e cifrado** (temp 0600 + rename + `chmod 0600`, caps de
  bytes/entradas/arquivos; só ciphertext+sha256+metadados); sobrevive a restart com a
  mesma chave+dir (`persisted:true`). Sem a env key, chave process-local e store só em
  memória (`persisted:false`, restart perde — detalhe em [`IMPRINT.md`](IMPRINT.md)).
- Decifra fail-closed: versão ≠1, `sha256` divergente, nonce/AAD/ciphertext
  adulterados ou chave errada → erro, sem estado.
- Clone (`imprint_clone`): por clone, novo processo/perfil; cookies via
  `Storage.setCookies` **antes** de navegar; navega para `url` ou para a
  primeira origem salva; espera `readyState==complete` (~10 s); restaura
  storage via `Runtime.evaluate` (pares injetados como JSON, sem splice de
  string); verificação pós-restore best-effort. Falha em qualquer clone
  encerra todos os clones spawnados na chamada.
- Fora do escopo atual: **IndexedDB não é capturado** — a captura declara
  `PartialCapture` explícito (`partial:true`/`capture`) em vez de fingir cópia completa
  (P2-04, `c7cd575`); AAD usa uma origem por envelope.

## 5. Flare e Vault

### `request_flare` → handoff atual + token interno

> **Atualizado pós-p4-relay (2026-12-15, `8304a9c`; ver [`FLARE-AUDIT-TUNNEL.md`](FLARE-AUDIT-TUNNEL.md) §8):**
> em aba **Raptor**, `request_flare` usa o lease `HumanControl` via `FlareActor` (pausa o
> agente, card in-tab como superfície humana, `EventLog` de campos fechados + `PauseJournal`;
> token out-of-band descartado no fim, nunca em output/audit/log). `run_handoff` legado fica só
> para aba não-Raptor/extensão; `mint_flare_token` foi removido. O texto histórico abaixo é
> preservado como retrato da lane anterior.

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

### `human_control` → takeover nativo do `rowser-stream` (flag Rowser)

- Implementado em `browse-relay/src/human_control.rs` (módulo separado para não inflar o
  `rowse.rs`), registrado por `rowse_tools()`: só existe com a flag Rowser ON. Ações
  `request`/`take_over`/`release`/`status`.
- Escopo obrigatório de **aba Raptor** (`driver:cdp:<raptor_id>`, `raptor_for_tab`): aba de
  extensão/perfil é recusada; `raptor_id` e `origin` fornecidos são apenas conferidos contra a
  aba (divergência = erro, a aba é autoritativa); a origem sai da URL do tab e tem de ser http(s).
- `request` faz `begin_challenge` + `take_over`: o lease pausa (`handoff_requested → paused`),
  o agente é considerado pausado para aquele escopo e o servidor de stream loopback
  (`127.0.0.1:0`, WS) é criado/bound no primeiro uso. `register_tab` (screencast) ou, com
  `region`, `register_tab_cropped` (`Page.captureScreenshot{clip}`) usando o `ViewMapping` real
  do tab (viewport/DPR/zoom lidos do driver).
- **Token/capability nunca sai na saída do tool**, em audit, evento ou erro. A entrega é
  out-of-band: `browse_relay::human_control::take_pending_token(relay, challenge_id)` (gancho
  interno de painel/teste, uso único) ou `WebhookNotifier` quando
  `OPENCODE_BROWSER_HUMAN_CONTROL_WEBHOOK` está configurado (o webhook manda só metadata; ver
  [`HUMAN-CONTROL.md`](HUMAN-CONTROL.md)).
- `status` devolve estado/lease/audit (metadados) e, via `StreamMetrics` do `rowser-stream`
  (RA-STREAM-07, `1f7f178`), contadores agregados de frames (`frames_sent`/`dropped_frames`/
  `coalesced_frames`/`status_dropped`) no status JSON aditivo — drop nunca silencioso. `release` revoga credenciais, desregistra o
  stream, para o servidor quando não há sessão e retoma o agente. `request_flare`/`handoff`
  continuam intactos como fallback.
- Pausa do agente: `GatedTab` cobre a superfície semântica do `TabDriver` e é provado nos testes
  do crate; as tools do relay usam o driver cru/`GuardedTabDriver`, então `protocol_send` e as
  demais tools **não** são bloqueadas por este lease nesta entrega (limite honesto, §8).
- **Atualização pós-p4-relay/p4-core (2026-12-15, `8304a9c`/`00ddb3e`; supersede o limite acima
  e os itens correspondentes da §9):** o gate de pausa foi fechado no dispatch do relay, no
  `GatedTab::protocol_send`, no `GuardedTabDriver::protocol_send`/`check_paused` e no
  `RelayBrowser::check_lease` do `execute` aninhado (`nested_execute_gate`); B10 está no stream
  (`FrameGate`); `take_over` em lease `Paused` com capability expirada **renova** o token
  single-use (`view:"renewed"`/`token_renewed`, o anterior é superseded, entrega OOB, deadline da
  pausa intocado); o audit ganhou `auth_renewed`/`disconnect` e o terminal é reconciliado.
  **Restam:** `execute` real não linkado nos testes do relay, `foreground`/`bringToFront` fora do
  `check_lease`, estado em memória, journal single-host, WS/JPEG sem TLS e WebRTC/QUIC não
  iniciado. Detalhe em [`FLARE-AUDIT-TUNNEL.md`](FLARE-AUDIT-TUNNEL.md) §8/§8.8.

### `vault_fill` delega `fill_secret`; `vault_totp` preenche TOTP; `rowser-vault` como lib

- `vault_fill` procura a tool `fill_secret` registrada no relay e chama com
  contexto/args intactos: mesma resolução cega `vault://`, mesmas guardas e
  mesma saída (`[hidden: N characters]`). Sem `fill_secret` registrada → erro
  claro. Nenhum caminho novo de segredo.
- `vault_totp` (browse-page, mesma flag) usa os mesmos args e a mesma
  resolução cega/guardas do `fill_secret`, mas o campo recebe o código TOTP
  RFC 6238 derivado da seed base32 resolvida: 6 dígitos, passo 30 s, SHA-1
  (`Totp::code_at` da `rowser-vault`; `vault_totp_at` é o gancho de teste dos
  vetores RFC). Saída `[hidden: 6 characters]`; seed e código nunca aparecem
  no output/erro/log, e só o código é registrado no registry da aba para
  scrub. Seed inválida → erro genérico, nada preenchido.
- `rowser-vault` (`SecretValue` zeroizado no drop, sem
  `Display`/`Serialize`; TOTP RFC 6238/4226 com relógio injetado) é
  dependência do `browse-relay` e do `browse-page`.

## 6. Contagem e superfícies MCP

| Flag | Relay/page com Rowser | Total registrado | Labs off |
|---|---|---|---|
| OFF (default) | 6 relay (nenhuma Rowser) | 36 | **35** |
| ON | 16 (6 relay + 10 Rowser do relay, incluindo `hunt` e `human_control`) + 1 Rowser da página (`vault_totp`) = 11 Rowser | 47 | 46 — **medido** `tools/list` (`all`, Labs off) |

Contagens **medidas via `tools/list` real** (LA-P0-04, `c00ac0f`): MCP stdio
`browse mcp --tools all` contra relay real + extensão fake, Labs `pdf` ligado pelo evento
`settings` — OFF 35 (pdf off) / 36 (pdf on), ON 46 (pdf off) / 47 (pdf on); bate com a
derivação de `local_tools()`/`surface.rs`. Superfície `plain` do OpenCode tem menos
(`execute` fora) e **não** foi medida. Teste `mcp_protocol` afirma os 11 nomes Rowser,
ausência com flag off, `proxyRef` no schema de `spawn_raptor` e os 3 `outputSchema`.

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
| `cargo test -p browse-relay --test rowse_tools --locked -- --test-threads=1` | 18 passed — fakes `Browser`/`TabDriver`, sem Chrome (inclui `act_*` e geolocation do Flank) |
| `cargo test -p browse-script --test execute_secret_guard --locked -- --test-threads=1` | 1 passed — P0-R3: `page.evaluate`/`locator.evaluate`/`$$eval` recusados em aba com segredo (fake harness, sem Chrome) |
| `cargo test -p rowser-raptor --locked -- --test-threads=1` | 5 unit + 16 integração (ator, cancelamento pai→filho, pausa, Failed→reposicao) |
| `cargo test -p rowser-pack --locked -- --test-threads=1` | 15 unit + 12 integração — Hunt validate/barrier/CollectAll/FailFast/timeout/drain, telemetria metadata-only; p95 barrier 8 ~0,9–1,2 ms |
| `cargo test -p rowser-pack --features fail --test soak --locked -- --test-threads=1` | 7 passed — soak curto (3 s) flat + failpoints/supervisor (P1-12); soak 300 s medido (39.538 hunts/316.304 tasks, RSS slope 0,63 kB/s); **soak 1 h medido** (485524/3884192, RSS slope -0,1 kB/s, EXIT:0) |
| `cargo test -p browse-cdp --test browser_context_lifecycle --locked -- --test-threads=1` | 2 passed — 100 browser-context create/dispose 512 ms (getBrowserContexts/getTargets/fds no baseline); 2 contexts isolam cookies/localStorage (`ace2d10`) |
| `cargo test -p browse-relay --test hunt_kill_supervisor --locked -- --test-threads=1` | 1 passed — kill PID Chrome mid-Hunt → `Failed/driver_lost` → reposição ≤1× em `CollectAll`, irmã segue, cleanup 0 (`dd41727`) |
| `cargo test -p browse-relay --test egress_tool --locked -- --test-threads=1` | **4 passed** — egress A/B distintos, bypass, DNS no proxy, **407 autenticado via tool HTTP+CONNECT** (`proxyRef`+`Fetch`, `a373bc7`), negativos zero-launch, WebRTC srflx local fora do proxy ([`EGRESS-MEASUREMENTS.md`](EGRESS-MEASUREMENTS.md)) |
| `cargo test -p rowser --test mcp_protocol --locked -- --test-threads=1` | 10 passed — conformance: `tools/list` 35/36/46/47 (`all`), tool desconhecida `isError:true` vs protocol errors `-32700`/`-32601`, `outputSchema` dos 3 tools (LA-P0, `c00ac0f`) |
| `cargo test -p rowser-stream --test stream_drop_metrics --locked -- --test-threads=1` | 1 passed (×3) — `StreamMetrics` coalesced/dropped contados sob flood, input segue (`1f7f178`, RA-STREAM-07) |
| `cargo test -p browse-cdp --test context_lifecycle --locked -- --test-threads=1` | 2 passed — 100 create/dispose volta ao baseline; kill de Chrome real → driver falha sem zumbi, relaunch ok |
| `cargo test -p browse-cdp --test raptor_flank --locked -- --test-threads=1` | 4 passed — TZ/locale/UA/viewport/geo por Raptor (Chrome real) |
| `cargo test -p browse-relay --test spawn_raptor --locked -- --test-threads=1` | 4 passed — OFF 6 / ON 16 relay (+`vault_totp` página), erro `isolated_context_not_available`, 2 Raptors reais |
| `cargo test -p browse-relay --test human_control --locked -- --test-threads=1` | 2 passed — OFF/ON da superfície e E2E real: scope recusado, request→status→WS auth/frame/pong→release, token só out-of-band |
| `cargo test -p browse-relay --test rowse_act_e2e --locked -- --test-threads=1` | 1 passed — `act` por ref/backend id em Chrome real (P3-07) |
| `cargo test -p browse-cdp --test raptor --locked -- --test-threads=1` | 6 passed — Chrome real, nível driver (launch/navigate/AX/isolamento/flank/proxy/quit) |
| `cargo test -p browse-cdp --test flank_hardening --locked -- --test-threads=1` | 5 passed — Chrome real descartável: HTTP proxy+407, HTTPS CONNECT+407→túnel TLS, SOCKS5, bypass, egress IPs distintos e auth sem mistura entre contextos |
| `cargo test -p browse-relay --test rowse_e2e --locked -- --test-threads=1` | E2E real Chrome (ver abaixo) — verde após `2099625`/`c523906`; 6 runs, 1 falha uma vez sob carga pelo watchdog que matou o Chrome de teste no trigger RSS antigo |
| `cargo test -p browse-page --lib --locked -- --test-threads=1` | 114 passed — inclui os 5 testes TOTP e o schema de `vault_totp` |
| `cargo test -p browse-relay --lib --locked` | 215 passed, 1 ignored |
| `cargo test -p browse-cdp --lib --locked` | 27 passed |
| `cargo clippy -p browse-relay --all-targets --locked -- -D warnings` / `-p browse-cdp …` | limpo |
| `cargo test -p rowser-vault --locked -- --test-threads=1` | 12 unit + 6 integração (vetores RFC 6238) |
| `cargo test -p rowser-flare --locked -- --test-threads=1` | 25 passed (token + pausa, protótipo da fase 4) |
| `cargo check -p rowser --locked` | ok (confere `local_tools` com a flag no build) |

**E2E real (executado):** `browse-relay/tests/rowse_e2e.rs` sobe um relay
temporário com as tools Rowser registradas e Chrome headless real:
`spawn_raptor` (com Flank) → `navigate`/`eval` → `ax_snapshot`
(compact/ax, filtros, budgets, sem valor de campo) → `imprint_save`/
`imprint_clone` (restauração de cookies/storage e isolamento entre clones) →
`request_flare` (timeout no headless; irmãos seguem respondendo) →
`destroy_raptor` (abas e processos Chrome encerrados). É a cadeia via relay
com Raptors reais (um processo Chromium headless por Raptor; até 3 vivos no
passo de clone) e Chrome próprio do teste; **não** cobre MCP stdio ponta a
ponta, Chrome do operador, `vault_fill`/`vault_totp` ao vivo (sem cofre no
harness), proxy no Flank nem OOPIF. Asserts são funcionais (sem p95/latência);
o cenário tem limite de 240 s. Flakes conhecidos: testes de página em Chrome
real (`browse-page --test chromium`) podem falhar por timing sob carga (ex.:
`fill_secret_checks_the_committed_url_after_a_redirect` falhou uma vez;
retry verde) e o watchdog de trabalho paralelo pode matar Chrome de teste sob
pressão de memória.

## 8. Limitações e pendências honestas

> **Atualização 2026-12-15 (`8304a9c`/`00ddb3e`):** os itens desta seção sobre Flare/HumanControl
> (`protocol_send` sem gate, B10 não wired, TTL token×pausa, ator de pausa não wired) estão
> **superados** pelo p4-relay + p4-core; ver §5 e [`FLARE-AUDIT-TUNNEL.md`](FLARE-AUDIT-TUNNEL.md)
> §8/§8.8. Continuam valendo os limites de memória/durabilidade, WS sem TLS, OOPIF/IME/touch real,
> WebRTC não iniciado e `execute` real não linkado nos testes do relay.

- **Sem pool multi-contexto compartilhado:** um processo Chromium por Raptor.
  `Target.createBrowserContext` foi provado em protótipo (fase 1) e é recusado
  pela sessão de aba da extensão (P1-11, [`CDP-LIMITS.md`](CDP-LIMITS.md)); não é
  usado no driver integrado. A tool `hunt` (P1-09) está registrada atrás da flag
  sobre `rowser-pack`/`rowser-raptor` com executores reais de Chrome (§3), mas o
  v1 não executa `steps`/JS por task — só spawn+url+title+destroy por Raptor.
- **Sem extensão para Raptor:** o Raptor não usa `chrome.debugger`/extensão;
  é CDP direto do processo próprio (WS local do endpoint DevTools impresso
  pelo Chromium; sem TLS neste canal).
- **Imprint:** sem env key o store é em memória e morre no restart; com env key
  persiste atômico 0600 só-cifrado (P2-06). **Sem IndexedDB real** — `PartialCapture`
  explícito (P2-04); verificação de clone best-effort; sessão/storage só na origem
  restaurada.
- **OOPIF/Flank:** a emulação de Flank é aplicada só à sessão-base da aba;
  filhos OOPIF/workers têm eventos roteados, mas não recebem a emulação — e
  `ax_snapshot` lê a sessão principal (conteúdo OOPIF pode ficar fora, como no
  protótipo da fase 3).
- **Proxy:** `--proxy-server`/`--proxy-bypass-list` por processo + **auth 407 via tool**
  (`a373bc7`): `flank.proxyRef` (resolver, binding `https://proxy.invalid`) + `Fetch` pump
  no `RaptorDriver` (`Fetch.enable` pré-navigate, `authRequired` Proxy→`continueWithAuth`,
  `requestPaused`→`continueRequest`). Medido **via tool** em [`EGRESS-MEASUREMENTS.md`](EGRESS-MEASUREMENTS.md)
  (`egress_tool` 4 testes): egress A/B distintos, bypass IPv4 real, DNS no proxy, HTTP 407
  autenticado → `proxied-ok`, HTTPS CONNECT autenticado → túnel TLS bytes>0 (página TLS não
  carrega: cert self-signed, sem flag insegura); negativos zero-launch/canário ausente;
  userinfo → `ERR_NO_SUPPORTED_PROXIES`, output `configured` sem segredo. Sem PAC.
  Limites: resolver real deve bindar a `https://proxy.invalid`, capability-mint falha
  fechado, SOCKS5/Digest/NTLM auth não medidos, sessão filha best-effort; egress
  público/STUN público/DNS intercept formal ainda não medidos.
- **Flare:** WebRTC/QUIC/stream deferidos; token interno é best-effort por
  chamada (cunhado e verificado na mesma chamada, nunca sai do processo — o
  replay cache do wiring atual não é compartilhado entre chamadas/processos);
  ator de pausa da crate não wired.
- **TOTP:** `vault_totp` wired atrás da flag. Base32 estrito do
  `rowser-vault` (maiúsculas, sem espaços internos/padding errado); sem skew
  além do step atual e sem garantia de código single-use (o step de 30 s é a
  janela); replay cache em memória, não durável.
- **`P0 execute` fechado com qualificação (P0-R3, `8c63bdb`):** o `browse-script`
  hospedeiro recusa `eval`/`page.evaluate`/`locator.evaluate`/`query`
  (`$$eval`/`evaluateAll`) em aba com registry de segredo preenchido — mesmo erro
  do `eval`, sem valor — **antes** do attach à página; teste
  `browse-script --test execute_secret_guard`. Tools de script fixo interno não são
  bloqueadas por essa guarda (cada uma tem recusa/scrub próprios). Dizer apenas
  "P0 execute aberto" sem essa qualificação está desatualizado (ver
  [`SECURITY.md`](SECURITY.md) §2/§6). Registry/capability seguem default off como antes.
- `TabOptions` do Raptor: o driver ignora opções na abertura (group/readOnly/
  keepOpen são política acima do driver, no relay); attach duplo à mesma aba
  não testado.
- **`human_control`:**
  - O gate `GatedTab` cobre a superfície semântica `TabDriver` (provado nos
    testes do crate), mas as tools do relay continuam usando o driver
    cru/`GuardedTabDriver`: `protocol_send` e as demais tools de escrita
    **não** são recusadas pelo lease nesta entrega. Não tratar a pausa como
    sandbox total do agente.
  - Entrega do token é out-of-band: o tool nunca o devolve. Sem painel/notifier
    integrado, o operador precisa de `take_pending_token` (gancho interno) ou
    do webhook configurado; o webhook manda metadata, não o capability.
  - `timeoutSeconds` é o TTL do capability inicial (1..300); o deadline de
    pausa do lease vem do engine (`OPENCODE_BROWSER_HUMAN_CONTROL_PAUSE_TIMEOUT`,
    default 600 s).
  - B10 (senha revelada bloqueia captura) não está wired no stream; frames são
    pixels do screencast/crop do driver.
  - Estado de controllers, graça e replay cache é em memória (restart perde);
    chave HMAC é process-local.
  - WS loopback sem TLS; sem WebRTC/QUIC; crop é poll de
    `captureScreenshot` (piso ~46 ms), não vídeo contínuo.
  - OOPIF/captcha em iframe cross-origin, IME real do SO e touch/pinch em
    device real não foram exercitados.
- **Fase 6 (Engine) não muda esta integração (Wave 1 @ `b6398f3` + `p6-05b`
  @ `2716885`):** o crate `rowser-engine` (P6-05 `e3f16ad`; `p6-05b`
  `46f4406`) expõe `trait Engine`/`CdpEngine` como fronteira de biblioteca,
  sem registro de tool, sem flag (`OPENCODE_BROWSER_ROWSER_TOOLS` segue
  controlando só as 11 tools Rowser) e sem acoplar fases 1–5 ao `cxx`;
  `ContentEngine` dirige host process por JSONL (`HostBackend`) com
  paridade de contrato/rollback provados sobre **host double** (crate
  26 testes) — `launch()` sem host segue fail-closed e nenhum host
  CEF/Chromium real foi medido. O scaffold `engine/**` (P6-04) é standalone
  (bridge hello-world 5/5 re-medido pela `p6-05b`, sem build Chromium).
  Superfície/paridade de produção seguem no caminho CDP atual; contagens
  35/36 OFF e 46/47 ON intactas (gate final re-mede). Detalhe e ressalvas
  em [`P6-ENGINE.md`](P6-ENGINE.md).
