# Rowser — P6-01 baseline: tells de headless/CDP no Raptor atual

> Medição preparatória do **P6-01** em 2026-12-15, worktree `/tmp/opencode/research-p6-tells`
> (branch `research-p6-tells` @ `0e3ce14`), Chrome for Testing `159.0.8154.59` headless via
> `launch_raptor`. Este doc **não abre o gate P6-03** e não inicia engine própria: é baseline +
> plano de spikes.
>
> Marcadores: **[E]** medido nesta execução · **[C]** lido no código/docs local · **[P]** leitura,
> proposta ou estimativa (não é fato nem medição).

## 1. Objetivo e gate

O P6-03 é a decisão go/no-go do operador e só existe se os **3 gatilhos** do
[`ARCHITECTURE.md`](ARCHITECTURE.md) §4 estiverem satisfeitos e assinados: (1) requisito de produção
impossível via CDP/headless depois de ≥1 ciclo tentado com evidência; (2) impacto medido — **>30%
das sessões bloqueadas por tells CDP/headless** ou **>100 Raptors/host inatingível no orçamento**;
(3) ≥1 senior C++/Chromium + build/QA por ≥2 trimestres aprovados. Sem isso, nada de
`//rowser`/`//content` [C].

O P6-01 é **medição preparatória**: mede os tells que um site anti-bot consegue ler do Raptor atual
e o custo de Raptors/host, para que o gatilho 2 seja decidido com número, não com impressão. O
aceite do [`ROADMAP.md`](ROADMAP.md) §9 pede % de sessões bloqueadas por tell e Raptors/host
atingível; sem corpus, amostra ≥200 sessões. Este doc entrega a sonda reproduzível, o baseline de
1 host/versão e o plano do corpus e dos spikes.

## 2. Metodologia

- **Harness:** `rust/crates/browse-cdp/tests/headless_tells.rs` (novo) sobe Chrome headless
  próprio com `launch_raptor` ([`browser.rs`](../../rust/crates/browse-cdp/src/browser.rs) `:116`):
  `--headless=new` (`:131`), `--disable-gpu` (`:136`), `--window-size` (`:138`),
  `--no-sandbox` por euid 0 (`:148`), perfil temporário 0700 e endpoint loopback [C]. Nunca usa o
  browser do operador, extensão ou relay vivo.
- **Origem:** fixture HTTP local em `127.0.0.1` (página estática), não `about:blank`, para que
  permissions, secure-context APIs e métricas de tela respondam como num site [E].
- **Sonda:** uma IIFE async devolvida por `TabDriver::evaluate` (`awaitPromise`, `returnByValue`,
  mundo `Main`), com cada acesso a Web API dentro de `try/catch` — API ausente vira `null`, nunca
  aborta a medição [E].
- **Duas configurações, mesmo processo/versão:**
  1. `default`: `FlankConfig` só com o executável.
  2. `flank`: UA próprio, locale `pt-BR`, TZ `America/Sao_Paulo`, viewport `1366×768` e
     `geolocation` (-23.55, -46.63, 50 m) — os campos de `FlankConfig` aplicados em `apply_flank`
     (`browser.rs:621-657`) [C].
- **Registro, não gate:** o teste imprime o JSON por configuração (`--nocapture`) e só afere a
  forma (todo grupo medido, `webdriver` bool, `languages` array, `plugins.length` número…). Valor
  mudar com a versão do Chrome não falha o baseline; Chrome ausente + env não setado = skip; env
  setado e launch falhando = panic [E].

Comando (cwd `rust/`, env do gate):

```bash
PATH=/root/.cargo/bin:$PATH CARGO_TARGET_DIR=/tmp/opencode/target-research-p6 CARGO_BUILD_JOBS=2 \
OPENCODE_BROWSER_CHROME=/tmp/opencode/chrome/chrome-linux64/chrome \
BROWSE_TEST_CHROME=/tmp/opencode/chrome/chrome-linux64/chrome \
cargo test -p browse-cdp --test headless_tells --locked -- --nocapture --test-threads=1
# test result: ok. 1 passed; 0 failed; ... finished in 0.79s
```

## 3. Sinais medidos no Chrome 159 headless do Rowser

Valores reais desta execução (host Linux x86_64, 48 CPUs, 32 GB reportados, root/`--no-sandbox`)
**[E]**. “Mitigação” é o que **poderia** mudar o sinal; só o que está marcado *aplicado* foi
exercitado aqui.

| Sinal | default | Flank | Leitura |
|---|---|---|---|
| `navigator.webdriver` | `true` | `true` | **TELL forte.** Esperado em automação; o Flank não muda. Mitigável por launch flag/CDP override (`AutomationControlled`) [P] — não aplicado. |
| `navigator.userAgent` | `… HeadlessChrome/159.0.0.0 …` | UA do Flank (`Chrome/159…`) | **TELL.** `headless_user_agent=true` no default; o Flank remove o `HeadlessChrome` (mitigação aplicada). |
| `navigator.appVersion` | idem com `HeadlessChrome` | idem com UA do Flank | Derivado do UA; mesmo tell/mitigação. |
| `navigator.userAgentData.brands` | `[Chromium 159, Not/A)Brand 8]` | `[]` | **TELL** já no default (Chrome for Testing se identifica “Chromium”, não “Google Chrome”); no Flank o override de UA **sem metadata esvazia** os brands e `platform` — pior. |
| `navigator.userAgentData.platform` | `Linux` | `""` | idem. |
| `navigator.platform` | `Linux x86_64` | idem | Esperado no host Linux; neutro. |
| `navigator.vendor` / `productSub` | `Google Inc.` / `20030107` | idem | Esperado em Chrome; neutro. |
| `navigator.language` / `languages` | `en-US` / `["en-US","en"]` | `pt-BR` / `["pt-BR"]` | Default plausível; Flank aplica locale (mitigação aplicada). Falta o segundo item (`pt`) típico de Chrome real — minor tell [P]. |
| `hardwareConcurrency` / `deviceMemory` | `48` / `32` | idem | Valores do host, não do headless; num servidor são atípicos. Sem API de override (só launch/ambiente) [P]. |
| `maxTouchPoints` / `ontouchstart` / `(pointer: coarse)` | `0` / `false` / `false` | idem | Desktop sem toque: consistente; neutro. |
| `plugins.length` / `mimeTypes` / nomes | `5` / `2` / PDF viewers | idem | Igual a Chrome moderno; **não** é tell neste build. |
| `window.chrome` / `chrome.runtime` | presente (`app/csi/loadTimes=true`, `runtime=false`) | idem | Esperado em página comum sem extensão; neutro. |
| `Notification.permission` | `default` | `denied` | No Flank o grant de geolocalização **derrubou** as outras permissões (ver §5). |
| `permissions.query` notifications/geolocation/camera/microphone | `prompt` ×4 | `denied`/`granted`/`denied`/`denied` | Perfil fresco = prompt; grant de geolocation muda o conjunto (tell introduzido pelo Flank). |
| `window.innerWidth × innerHeight` | `1280 × 577` | `1366 × 768` | **TELL** no default: `innerHeight` 577 ≠ `outerHeight` 720 mesmo sem UI de browser. Flank iguala inner/outer (mitigação parcial). |
| `window.outerWidth × outerHeight` | `1280 × 720` | `1366 × 768` | `--window-size` é o outer; viewport por CDP muda ambos no Flank. |
| `screen.width × height` (avail) | `800 × 600` (`800 × 600`) | `800 × 600` | **TELL forte e persistente:** tela default de headless, menor que a janela. Mitigável por `Emulation.setDeviceMetricsOverride` com `screenWidth/screenHeight` [P] — não aplicado. |
| `screen.colorDepth` / `pixelDepth` / orientation | `24` / `24` / `landscape-primary` | idem | Plausível; neutro. |
| `window.screenX/Y`, `devicePixelRatio` | `10`, `10`, `1` | idem | Coordenadas estranhas para uma janela headless; DPR 1 esperado. |
| `WebGL` (`WEBGL_debug_renderer_info`) | **`available:false`** | idem | **TELL forte:** `--disable-gpu` sem fallback SwiftShader nega contexto WebGL. Mitigável por flags de GPU/SwiftShader [P] — não aplicado. |
| `navigator.gpu` (WebGPU) | `true` | `true` | Superfície inconsistente: WebGPU exposto com WebGL negado; tell extra [P]. |
| `speechSynthesis.getVoices().length` | `0` | `0` | **TELL:** sem vozes. Mitigável com flags/áudio fake [P]. |
| `mediaDevices.enumerateDevices()` | `count: 0`, `kinds: []` | idem | **TELL:** sem câmera/microfone/áudio. Mitigável por `--use-fake-device-for-media-stream` [P]. |
| `Intl.DateTimeFormat().resolvedOptions().timeZone` | `UTC` | `America/Sao_Paulo` | Default UTC é atípico para usuário real; Flank mitiga (aplicado). |
| `navigator.connection` | `4g`, rtt `100`, downlink ~`1.4` | idem | Valores sintetizados plausíveis; neutro. |
| `prefers-color-scheme: dark` / `prefers-reduced-motion` | `false` / `false` | idem | Default plausível; neutro. |
| `document.visibilityState` / `hasFocus` | `visible` / `true` | idem | Esperado no headless new; neutro. |
| `navigator.pdfViewerEnabled` / `cookieEnabled` / `onLine` / `doNotTrack` | `true` / `true` / `true` / `null` | idem | Esperado; neutro. |
| `console.debug` descriptor é getter (`Runtime.enable` tell) | `false` | `false` | Tell clássico de CDP **não** observado neste build. |

Resumo: o Flank muda UA/`headless_ua`, locale, TZ e viewport; **não** muda `webdriver`, screen,
WebGL, mídia/áudio, hardware, plugins nem o objeto `chrome`; e **introduz** tells novos (brands
vazios, permissões alheias `denied`).

## 4. O que é estrutural, o que é mitigável

Nesta medição **nenhum tell se provou estrutural de CDP/headless** [P]: todos os sinais vieram de
configuração de launch/Flank (UA, viewport, TZ, locale, GPU, mídia, automação), não de algo que só
um embedder `//content` resolveria. Distribuição:

- **Mitigado pelo Flank hoje:** `HeadlessChrome` no UA, `navigator.language/languages`, TZ,
  `inner/outerWidth/Height` [E].
- **Mitigável por launch flag/CDP, não exposto hoje:** `navigator.webdriver` (flag de
  `AutomationControlled`), WebGL (GPU/SwiftShader), screen size (`screenWidth/screenHeight` do
  `setDeviceMetricsOverride`), vozes de áudio e devices de mídia (fake devices) [P].
- **Não mitigável por página/Flank atual:** `hardwareConcurrency`/`deviceMemory` do host (sem API de
  override) [P].
- **Introduzido pelo Flank:** brands de `userAgentData` vazios e permissões não relacionadas
  `denied` quando há grant de geolocation [E].

Conclusão honesta: o baseline mostra que o Raptor é **detectável como headless** (`webdriver`,
UA, tela, WebGL), mas não mostra um bloqueio que exija engine própria. Isso é exatamente o que o
gatilho 2 precisa ser medido contra sites reais (§6).

## 5. Efeito colateral do Flank medido

Com `geolocation` no Flank, `Browser.grantPermissions {["geolocation"]}` faz
`permissions.query` de notifications/camera/microphone e `Notification.permission` responderem
`denied` em vez de `prompt` [E]. Isolamento rodado nesta lane: a mesma configuração **sem**
geolocation volta a `prompt` ×4 [E]. Nenhum doc atual descreve isso; é um tell de graça para quem
usa geolocation no Flank. Candidato a nota/issue do produto (fora do escopo desta lane mudar código)
[P].

## 6. Limitações

- **1 host, 1 versão:** Chrome for Testing `159.0.8154.59`, Linux x86_64, root/`--no-sandbox`,
  `--disable-gpu`. Valores como 48 cores/32 GB são do host desta execução, não do produto.
- **Sem site anti-bot real:** nenhum Cloudflare/DataDome/Akamai/hCaptcha; nada de % de bloqueio.
- **Sem fingerprint de rede/TLS:** nada de JA3/JA4, headers, HTTP/2 fingerprint, WebRTC/DNS leak,
  proxy/egress; sem fingerprint de canvas/áudio/fontes (só presença de superfícies).
- **Sem comportamento:** nenhum sinal de mouse/teclado/timing.
- **1 Raptor por configuração**, sem pressão de memória nem concorrência; nada de Raptors/host.
- **Só superfície de página:** não mede canais laterais do browser-level CDP (`Runtime.enable`
  clássico não apareceu, mas outros podem existir).

## 7. O que medir num corpus real (gatilho 2) e como

Objetivo: decidir >30% de sessões bloqueadas por tells ou >100 Raptors/host inatingível [C].

1. **Corpus versionado:** fixtures locais + páginas públicas sem login (incluindo as que usam
   challenge), depois páginas logadas só em fixture. Fixar Chrome/versão e Flank.
2. **≥200 sessões** (aceite do ROADMAP) por configuração, 1 Raptor por sessão, registrando por
   sessão: status HTTP, redirects, headers de challenge (`cf-mitigated`,
   `/cdn-cgi/challenge-platform/`), iframes de captcha, interstício “verificando…”, 403/429.
3. **Classificar** `ok` vs `bloqueado` e rodar a sonda do §3 na mesma sessão: guardar o JSON de
   tells junto do veredito, para correlacionar bloqueio × sinal.
4. **Separar tell de reputação:** o mesmo corpus/IP com proxy de egresso limpo e com perfil novo;
   sem isso não se atribui bloqueio a tell CDP [P].
5. **Capacidade:** medir RSS p50/p95 por Raptor, CPU e o número máximo de Raptors simultâneos antes
   do limite de memória do host/orçamento → Raptors/host atingível.
6. **Só abrir P6-01 formal** se um dos termos do gatilho 2 aparecer medido; senão registrar “abaixo
   do gatilho” e não iniciar engine [C].

## 8. Plano de spikes S1–S6 (pronto para executar)

Isolados em `/tmp/opencode` ou VM descartável, sem segredo e sem browser vivo; artefato = tabela
curta + decisão. Consolidado da pesquisa de engines em [`RUST-ENGINES.md`](RUST-ENGINES.md) [C][P].

| ID | Candidato | Como rodar | Mede / go-no-go |
|---|---|---|---|
| S1 | **Obscura** | Baixar release pinada em `/tmp`, subir em fixture local + corpus público pequeno; CDP por socket local | RSS de pico (`/proc`), startup, load; fidelidade vs Chrome pinado (DOM visível, screenshot); `getFullAXTree`/`getPartialAXTree` com `backendDOMNodeId`; `createBrowserContext`; go = paridade de leitura sem erro de desserialização |
| S2 | **OxiBrowser** | Idem S1 + modo Ghost (`serve --mcp --ghost`) | Mesmos números + `native_observe`/`act`; ownership Ghost (agente bloqueado na posse, snapshot fresco no resume, refs invalidadas); no-go se input/screencast não sustentar drag de fixture |
| S3 | **Proxy/egresso** Obscura/Oxi | Fixture local HTTP/HTTPS/SOCKS (reusar harness de [`flank_hardening`](../../rust/crates/browse-cdp/tests/flank_hardening.rs)) | Egress distinto por contexto/sessão, bypass, 407; WebRTC/DNS = limitação declarada; go = mesmo critério do Raptor atual |
| S4 | **Servo embedder** mínimo (servoshell/WebView) | Worktree descartável; carregar corpus + teste explícito de challenge Cloudflare | AX via AccessKit (hoje sem iframe/`ActionRequest`); só avança se o critério §4-P1.3 (AX iframe+ação, corpus c/ Cloudflare, licença MPL aceita) for satisfeito |
| S5 | **Ladybird** alpha | VM/worktree descartável, `--headless`, BiDi básico | Estabilidade no corpus (qualquer crash recorrente = no-go até sair do alpha), process-per-origin desligável, memória |
| S6 | **Clientes CDP** (chromiumoxide vs chromey mínimo) | Contra o Chrome pinado e contra o parser de S1 | Tempo de build dos tipos gerados, taxa de comandos, handler/backpressure; decisão só para fallback atrás de trait, não para trocar `browse-cdp` |

Harness padronizado para todos: mesmo corpus versionado, RSS p50/p95 por sessão, startup frio, tempo
até `networkidle`, nós AX mantidos e tokens pelo mesmo método do P3-09, round-trip de ação, fps/CPU
de screencast e teste de kill (crash de um worker não derruba os irmãos) [P].

## 9. Critérios de promoção de backend alternativo

Todos, medidos no mesmo corpus pinado [P] (amarrados ao gatilho 2 [C]):

1. **Paridade de ação ≥95%** dos nós acionáveis (mesma meta do P3-10).
2. **Egresso distinto + 407** provados (HTTP e HTTPS `CONNECT`).
3. **AX sem expor `value`** (senha/segredo nunca em claro).
4. **Sem regressão de HumanControl** (drag/input/latência vs baseline).
5. **E** redução de RSS ≥50% a paridade igual **ou** desbloqueio de >100 Raptors/host no orçamento.

Sem os cinco, o spike não vira dependência. Licença/segurança entram como gate próprio (MPL do
Servo pede revisão jurídica; CEF exige auditoria de notices) [P].

## 10. Custos e riscos

- **Manter Chromium headless:** custo zero novo, fidelidade web e CDP profundos, limites conhecidos
  ([`CDP-LIMITS.md`](CDP-LIMITS.md) cobre o lado da extensão). Riscos: tells de headless/automação
  (§3) e RSS por Raptor.
- **Backend alternativo:** engine imatura (Obscura/Oxi), gaps de AX/Flank/input/IDB, dependência
  nova, supply chain, licença e manutenção; Servo/Ladybird sem CDP equivalente [C][P].
- **`//content`/CEF:** 1,5–2 FTE C++, build/CI pesados, checkout ≥100 GB e 45–120 min de build
  (ROADMAP P6-04); CEF reduz o custo mas não é decisão sem P6-02 [C].
- **Risco de método:** corpus confundido por reputação de IP; tells mudam entre versões do Chrome;
  não iniciar engine por entusiasmo antes do P6-03 [C].

## 11. Decisão recomendada

**Manter Chromium headless + processo-por-Raptor agora.** P6-01 permanece medição: só abrir
P6-01 formal/P6-02 se o corpus real mostrar o gatilho 2; se abrir, **CEF primeiro** no comparativo
do P6-02. Nenhuma engine começa sem o P6-03 do operador [C][P].

Melhorias de Flank que o baseline sugere (fora desta lane; cada uma com teste):
`screenWidth/screenHeight` no `setDeviceMetricsOverride`, revisar o grant de geolocation (§5),
avaliar flag/override de `AutomationControlled`, habilitar fallback de GPU/SwiftShader e fake audio
devices [P].

## 12. Evidência e links

- Teste: `rust/crates/browse-cdp/tests/headless_tells.rs` (novo; 1 teste, Chrome real).
- Gates rodados: `cargo test -p browse-cdp --test headless_tells --locked -- --nocapture
  --test-threads=1` (1 passed); `cargo clippy -p browse-cdp --all-targets --locked -- -D warnings`
  (0); `cargo fmt --all -- --check` (0).
- Relacionados: [`RUST-ENGINES.md`](RUST-ENGINES.md) (pesquisa/plano de motores),
  [`CDP-LIMITS.md`](CDP-LIMITS.md) (o que a extensão/relay expõe), [`INTEGRATION.md`](INTEGRATION.md)
  §3 (Raptor = processo) e [`ROADMAP.md`](ROADMAP.md) §9 (P6-01..P6-05).
