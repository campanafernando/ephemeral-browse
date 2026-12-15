# Rowser — motores Rust, FFI, automação e headless para agentes

> Nota consolidada (lane `research-docs`, 2026-12-15), a partir de
> `rust-engines-research.md` (333 linhas) + `rust-engines-research-report.md`.
> Somente documentação: nenhum código, Cargo, teste, browser vivo ou relay foi tocado.
> Fontes públicas acessadas em **2026-12-15** (URLs na §6).
> Marcadores: **[E]** evidência em fonte externa lida · **[C]** código/doc local do Rowser ·
> **[P]** proposta/julgamento desta nota (não é fato nem medição).
> Números de terceiros são atribuídos à fonte; RSS/latência de alternativas **não** foram
> medidos nesta consolidação. Estado de marcas/produto: ver `RESEARCH-SYNTHESIS.md`.

## 1. Sumário, metodologia e scorecard

### 1.1 Conclusão em 5 linhas

1. **Não trocar a engine de produção agora.** O caminho atual — Chromium headless pinado,
   processo-por-Raptor via driver próprio `browse-cdp`, extensão protocolo v3 e 35 tools
   default preservadas — segue sendo o único com fidelidade web, CDP profundo
   (AX/`backendNodeId`, Storage, Input, screencast) e evidência local medida nas fases 0–5 **[C]**.
2. **Nenhuma alternativa Rust avaliada entrega, hoje, o conjunto** baixa memória +
   isolamento por processo/contexto + fidelidade JS/CSS real + AX acionável + input/stream HITL +
   Flank/egresso provado + maturidade de produção **[E]** (scorecard é julgamento **[P]**).
3. **Obscura e OxiBrowser são os concorrentes/inspirações mais relevantes para agentes**:
   CDP-compatíveis e leves segundo os próprios benchmarks **[E]**, mas com engine própria em
   evolução, lacunas de AX/emulação/input a verificar em versão pinada e sem o modelo
   Flank/vault/lease do Rowser **[E][P]**.
4. **Servo e Ladybird são engines reais e ativas** (Servo 0.9.0 em 2026-12-11 **[E]**;
   Ladybird alpha público em 2026-11-23 **[E]**), porém nenhuma é drop-in de automação:
   falta CDP equivalente e, no Servo, AX ainda é unidirecional/sem iframes **[E]**; no
   Ladybird, o alpha teve volume alto de crash reports na primeira semana **[E]**.
5. **A fase 6 continua gated.** Engine própria (fork Chromium `//content`, CEF, Servo ou
   outra) só com os 3 gatilhos objetivos + 1,5–2 FTE C++ e decisão do operador (P6-03);
   esta nota não abre esse gate **[C]**.

### 1.2 Metodologia e critérios

Fontes obrigatórias do brief lidas na íntegra ou nos trechos decisivos e cruzadas com
`ARCHITECTURE.md`/`ROADMAP.md`/`TOOLS.md`/`INTEGRATION.md`, vault
`docs/vault/fronts/rowser/*`, `PHASE-HANDOFF.md`, ADDENDUM §7/§7.1/§7.2, `stream-research.md`
e `rust-research-report.md` **[C]**.

Pesos do scorecard (soma 100, julgamento **[P]** calibrado na intenção Rowser): fidelidade
web/JS/CSS 14 · integração com agentes (AX/snapshot/input/stream/HITL) 14 · baixo RSS 12 ·
isolamento de processos/contextos 12 · CDP/WebDriver/BiDi/MCP 12 · segurança/Flank/egresso 10 ·
headless real 8 · maturidade/ecossistema 8 · licença 4 · custo/manutenção 3 · esforço de
adoção 3. Nota 5 = forte para o Rowser, 0 = ausente/contraindicado. Clientes de protocolo
(§2.3) não são engines e aparecem separados.

### 1.3 Scorecard qualitativo (julgamento [P] sobre evidências [E]/[C] da §2)

| Opção | RSS | Isol. | Headless | Fidelidade | Proto/MCP | Agente/HITL | Flank/Seg | Maturid. | Licença | Veredito Rowser |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---|---|
| **Chromium headless atual (baseline)** | 2 | 5 | 5 | 5 | 5 | 5 | 4 | 5 | BSD-3* | Manter em produção (fases 0–5) |
| Servo (embedder/WebView) | 3 | 2 | 3 | 3 | 2 | 2 | 2 | 3 | MPL-2.0 | Watch + protótipo fora de produção |
| Ladybird (C++/Rust, alpha) | 3 | 4 | 2 | 3 | 3 | 2 | 2 | 1 | BSD-2 | Watch; spike BiDi/headless só medido |
| Blitz (HTML/CSS, no-JS) | 4 | 1 | 2 | 1 | 0 | 1 | 1 | 2 | MIT/Apache (+MPL em `stylo_taffy`) | Só previews/UI no-JS futuras |
| Obscura (V8 Rust + CDP) | 5 | 3 | 5 | 2 | 4 | 3 | 2 | 2 | Apache-2.0 | Concorrente/inspiração; spike barato |
| OxiBrowser (Boa/Blitz + CDP) | 5 | 3 | 5 | 2 | 4 | 4 | 3 | 1 | MIT | Concorrente/inspiração (Ghost HITL); spike barato |
| Wry/WebViews de SO | 2 | 1 | 1 | 4 | 1 | 1 | 1 | 4 | MIT/Apache | Só UI/embed de produto, nunca engine de agentes |
| CEF (comparador P6-02) | 2 | 4 | 4 | 5 | 3 | 3 | 3 | 4 | BSD-3* | Primeiro spike se o gate da fase 6 disparar |
| chromiumoxide / chromey (clientes CDP) | n/a | n/a | n/a | n/a | 5 | 3 | 2 | 3 | MIT/Apache | Referência/fallback atrás de trait |
| thirtyfour / fantoccini (clientes WebDriver) | n/a | n/a | n/a | n/a | 4 | 2 | 1 | 4 | MIT/Apache | Harness de conformidade, não driver principal |

\* Chromium/CEF: licença BSD-3 no projeto, com `third_party/` de licenças mistas — auditoria
de notices obrigatória antes de distribuir **[C]**.

## 2. Análise por categoria/tecnologia

### 2.1 Engines nativas: Servo, Ladybird, Blitz

**Servo** — engine Rust de embedder, governança Linux Foundation Europe, WebView API,
releases mensais **[E](https://servo.org/)**. Resolve: embedding Rust-native sem bundlar
Chromium inteiro nem WebView de SO inconsistente **[P]**; parcial: fidelidade crescente —
0.9.0 (2026-12-11) carrega Google Docs com flag experimental, mostra o widget Cloudflare mas
“verification doesn’t pass yet” **[E](https://servo.org/blog/2026/12/11/servo-0.9.0-release/)**,
ou seja, o caso que mais importa ao Flare ainda falha **[P]**. Não resolve automação: não há
CDP equivalente; existe `servodriver` (WebDriver clássico) com melhorias recentes de espera
de load/novas janelas **[E](https://servo.org/blog/2026/12/11/servo-0.9.0-release/)**. AX: o
Servo Book expõe `TreeUpdate` via AccessKit ao embedder, mas registra “we don’t yet support
`ActionRequest`s” e não há árvores de acessibilidade em iframes
**[E](https://book.servo.org/design-documentation/accessibility/for-embedders.html)** — sem
ação por nó, não substitui o `act` por `backendNodeId` **[P]**. Memória reportada pela
própria equipe no Speedometer 3.1 (média 2.833→1.063 MB, pico 4.883→1.255 MB entre 0.6.0 e
0.9.0, mesmo laptop) **[E](https://servo.org/blog/2026/12/11/servo-0.9.0-release/)** — custo
de benchmark da engine inteira, **não** RSS por sessão comparável ao Raptor **[P]**.
Licença MPL-2.0 (copyleft por arquivo) **[E](https://github.com/servo/servo)** — compatível
com uso comercial, mas muda o modelo Apache-2.0/MIT do Rowser **[C]** e pede revisão
jurídica **[P]**.

**Ladybird** — engine independente escrita do zero (C++ com partes crescentes em Rust:
LibJS runtime, Wasm engine, style, DOM/IDB/Streams e, em nov/2026, mais da metade das
interfaces web em Rust) **[E](https://ladybird.org/newsletter/2026-10-31/)**. Resolve:
isolamento por processo mais aprofundado entre as alternativas — renderer por site
cross-origin, rede por site, decoders de áudio/imagem por renderer
**[E](https://ladybird.org/newsletter/2026-10-31/)**; WPT reportado de 2.184.722 subtests
passados em out/2026 **[E](https://ladybird.org/newsletter/2026-10-31/)**. Não resolve
(ainda): saiu do pre-alpha para alpha público em 2026-11-23 (macOS/Linux)
**[E](https://ladybird.org/newsletter/2026-11-30/)** e, nos primeiros 8 dias, recebeu 3.762
reports voluntários (2.315 sites quebrados, 1.447 crashes)
**[E](https://ladybird.org/newsletter/2026-11-30/)** — maturidade insuficiente para produção
de agentes **[P]**. O split UI/Hub de nov/2026 registra que nenhum dos dois processos é
sandboxed ainda **[E](https://ladybird.org/newsletter/2026-11-30/)**. Headless/automação:
`--headless=terminal` (render em terminal via protocolo Kitty graphics)
**[E](https://ladybird.org/newsletter/2026-11-30/)** e WebDriver BiDi citado entre as APIs
adicionadas em out/2026 **[E](https://ladybird.org/newsletter/2026-10-31/)**; CDP não é a via
primária. AX: suporte inicial a VoiceOver/Orca em out/2026
**[E](https://ladybird.org/newsletter/2026-10-31/)**, sem evidência de snapshot AX acionável
por agente **[P]**. Memória: nov/2026 passou a compartilhar processo entre abas da mesma
origem (configurável), descartar abas de fundo e corrigir páginas que consumiam GBs (relatos
de 13 GB→0,3 GB numa página, Google Docs 2,5 GB→0,3 GB)
**[E](https://ladybird.org/newsletter/2026-11-30/)** — volatilidade, não RSS por Raptor; o
compartilhamento por origem, se ligado, conflita com “1 Raptor = 1 processo/contexto”
**[P]**. Licença BSD-2-Clause **[E](https://ladybird.org/newsletter/2026-10-31/)**; anúncio
em 2026-06 de não aceitar mais PRs públicos de não-mantenedores (fonte secundária) —
supply/governança a confirmar antes de qualquer dependência **[P]**.

**Blitz** — engine HTML/CSS modular em Rust (DOM próprio, Stylo para CSS, Taffy para
layout, Parley para texto, html5ever) **[E](https://github.com/DioxusLabs/blitz)**.
Resolve: render sem JS de sites e previews e superfícies UI próprias via Dioxus
**[E](https://github.com/DioxusLabs/blitz)**. Não resolve agente: está em **beta**, declara
explicitamente que **não** fornece WebRTC, WebSockets, Bluetooth, localStorage etc. (crates
opt-in do hospedeiro) e ainda não tem bindings para outras linguagens
**[E](https://github.com/DioxusLabs/blitz)** — sem JS de página, sem storage e sem rede de
browser, não há Raptor **[P]**. Acessibilidade é meta via AccessKit
**[E](https://github.com/DioxusLabs/blitz)**, não canal AX de agente entregue **[P]**.
Licença dual Apache-2.0/MIT, com `stylo_taffy` também sob MPL-2.0
**[E](https://github.com/DioxusLabs/blitz)**. Papel plausível: preview/markdown e embeds de
UI do produto, nunca a engine de automação **[P]**.

### 2.2 FFI em browsers tradicionais e o comparador CEF

**Chromium Rust in-tree** — Rust é “só mais uma ferramenta”, sem aprovação especial; ponte
padrão é **cxx**, com **Crubit** para C++ chamar Rust (com limitações) e **Mojo** como
alternativa de serviço que evita interop direta; testes usam gtest via
`rust_gtest_interop` (sem `#[cfg(test)]` no modelo comum), features instáveis exigem
aprovação do time Rust-in-Chrome, e `unsafe` é opt-in por target GN
**[E](https://chromium.googlesource.com/chromium/src/+/main/docs/rust/README.md)**, cruzado
com pesquisa local **[C]**. Para o Rowser: Rust dentro do Chromium **não** dispensa o fork
C++ `//content` nem barateia a fase 6; só entraria como `rowser-ffi` tardio atrás do gate
**[P]**. **Firefox Oxidation** — Rust obrigatório desde o FF54; primeiros componentes
grandes `encoding_rs` (FF56) e Stylo (origem Servo, FF57), além de WebRender do Servo
**[E](https://wiki.mozilla.org/Oxidation)** (fetch direto bloqueado por bot-wall; via busca
— limitação na §6). Relevância: proveniência e o driver BiDi/Firefox já existente **[C]**,
não um caminho de dependência novo **[P]**. **CEF (comparador P6-02, não engine Rust)** —
framework BSD para embutir Chromium com APIs estáveis, binários pré-compilados por branch
e render off-screen **[E](https://github.com/chromiumembedded/cef)**. Primeira alternativa
a avaliar se o gate disparar (custo de build/CI/binário/licença vs fork próprio) **[C]**
(`ROADMAP.md` P6-02); o spike deve medir request contexts, DevTools/CDP e sandbox na
versão pinada **[P]**.

### 2.3 Automação por protocolos: clientes CDP e WebDriver/BiDi

**chromiumoxide** — API async de alto nível sobre CDP (só runtime Tokio), tipos gerados
dos PDL do Chromium (~60 mil linhas geradas, compilação mais lenta), `Handler` que precisa
ser dirigido continuamente e fetcher opcional
**[E](https://github.com/mattsse/chromiumoxide)**. Resolve: referência de tipos PDL e
fallback rápido de cliente CDP **[P]**. Não resolve: é cliente do mesmo Chromium — não
reduz tell CDP/headless nem RSS **[P]**; o `browse-cdp` próprio já cobre launch
browser-level, flat sessions, input/screencast e `protocol_send` com guardas do relay
**[C]**, então trocar o driver agora é reescrita sem ganho de engine **[P]**.
**chromey** — fork do chromiumoxide (spider-rs) que declara manter o CDP atualizado e
adicionar SIMD (`sonic-rs`), handler paralelo por página, adblock/firewall/cache e
`io_uring` como features **[E](https://github.com/spider-rs/chromey)**. Cada feature extra
(cache em disco, firewall, fetcher) é superfície de supply desnecessária; se usado em
spike, ligar o mínimo (`simd`) e desligar o resto **[P]**. Licenças MIT/Apache-2.0 nos
dois **[E]**. **thirtyfour / fantoccini** — clientes Selenium/WebDriver: o thirtyfour
declara todos os métodos W3C de WebDriver/WebElement, CDP tipado (default) com eventos via
`cdp-events` e WebDriver BiDi opt-in via feature `bidi`, MSRV Rust 1.88 e licença MIT OR
Apache-2.0 **[E](https://github.com/stevepryde/thirtyfour)**; o fantoccini é o cliente
WebDriver clássico (via driver externo como chromedriver/geckodriver)
**[E](https://docs.rs/fantoccini/latest/fantoccini/)** (manutenção atual não verificada em
profundidade — limitação na §6). Resolve: harness de conformidade cross-protocolo (o fork
já tem `browse-bidi` e `browse-conformance`) **[C]**; não resolve: WebDriver clássico não
expõe AX com `backendNodeId`, Storage particionado, emulação por contexto, screencast com
crop no mesmo nível do CDP direto **[P]**. BiDi é a via portável futura, mas no Chromium
atual parte do ecossistema ainda mapeia para CDP — não assumir independência de CDP sem
medir na versão pinada **[P]**.

### 2.4 Headless nativos para agentes: Obscura e OxiBrowser

**Obscura** — engine Rust headless com JavaScript via V8 (`deno_core`), DOM próprio,
servidor CDP para Puppeteer/Playwright e servidor MCP stdio/HTTP
**[E](https://github.com/h4ckf0r0day/obscura)**; análise secundária da MindStudio
(2026-09-05) descreve binário único, conversão para markdown e ~30 MB / ~85 ms segundo
benchmarks do próprio projeto, contra >200 MB do headless Chrome
**[E](https://www.mindstudio.ai/blog/obscura-headless-browser-scraping)**; o README upstream
traz 51/84/78 ms (estático/JS+XHR/dinâmico) vs ~500–800 ms do Chrome
**[E](https://github.com/h4ckf0r0day/obscura)**. Tratar como benchmark do fornecedor: teste
secundário independente reportou ~38 MB/sessão vs 532 MB de Chromium na mesma página, com
possíveis divergências de página real — não reproduzido aqui
**[E](https://dev.to/chikitins/what-obscura-is-the-rust-headless-browser-for-ai-agents-49fc)**.
Resolve: scraping/extração leve de páginas JS para markdown, com
`createBrowserContext`/`disposeBrowserContext`, Storage cookies, Fetch interception,
screenshot/PDF e screencast listados no CDP **[E](https://github.com/h4ckf0r0day/obscura)**;
SSRF por padrão (bloqueia IPs privados, com flag para dev local) e workers multi-processo
com reciclagem por RSS/idade/conexões **[E](https://github.com/h4ckf0r0day/obscura)**.
Não resolve (ainda provado): rendering declarado “evolving independent engine” — cauda
longa de CSS, algumas Web APIs, mídia e rasterização de fontes “may differ from Chromium”
**[E](https://github.com/h4ckf0r0day/obscura)**; a tabela CDP lida não lista o domínio
Accessibility, e a issue #12 (fechada em 2026-04-27 com PR de `getFullAXTree`) mostra que
clientes como Playwright MCP falhavam por resposta sem `nodes`
**[E](https://github.com/h4ckf0r0day/obscura/issues/12)** — AX acionável
(`getPartialAXTree`, `backendDOMNodeId`, bounds) precisa ser medido na versão pinada **[P]**;
sem evidência de emulação Flank completa (TZ/locale/geo), proxy auth 407, wheel/IME/touch
no Input, IndexedDB ou lease HITL **[E][P]**. Apache-2.0, engine aberta sem feature
gating, Obscura Cloud hospedado em construção
**[E](https://github.com/h4ckf0r0day/obscura)** — privacidade de uso em
produção/self-host continua decisão nossa **[P]**.

**OxiBrowser** — headless Rust para agentes: JS puro Rust via `boa_engine` (sem V8), HTML
via html5ever, render via pipeline Blitz/Stylo/Taffy/Parley, servidor CDP de 12 domínios
e CLI agent-first (`fetch --json`, `session`, `repl`, `agent`, MCP)
**[E](https://github.com/project-oxi/oxibrowser)**; o README afirma ~44 MB de binário,
~50 ms de cold start e ~8 MB de memória base **[E](https://github.com/project-oxi/oxibrowser)**
— auto-declarado, não reproduzido. Resolve: o desenho de HITL mais próximo do Rowser fora
do fork — o modo Ghost (`serve --mcp --ghost`) usa socketpair AF_UNIX herdado como
supervisor local, bloqueia operações do agente durante a posse humana, invalida refs na
troca de época e exige snapshot fresco de todas as abas no resume
**[E](https://raw.githubusercontent.com/project-oxi/oxibrowser/main/docs/ghost-handoff.md)**;
`native_observe`/`native_act` com refs ligadas ao snapshot e budgets de token no `repl`
**[E](https://github.com/project-oxi/oxibrowser)**. Não resolve: o próprio doc Ghost diz
que scripts/rede **não** congelam, que os eventos humanos são sintéticos
(`human_input:false`, `isTrusted:false`) e que “a human browser surface … [is] not
implemented here” **[E](https://raw.githubusercontent.com/project-oxi/oxibrowser/main/docs/ghost-handoff.md)**
— ownership de comandos, não controle humano nativo no mesmo pipeline como exige a
decisão §7.2 do Rowser **[C]**. A tabela CDP de 12 domínios não lista Accessibility nem
`Target.createBrowserContext` (lista `createTarget`/`getTargets`/`attachToTarget`)
**[E](https://github.com/project-oxi/oxibrowser)**; o cookie jar declara CHIPS/
particionamento **[E](https://github.com/project-oxi/oxibrowser)**, mas IndexedDB,
emulação Flank completa e screencast com crop/lease não foram evidenciados no README
**[P]**. Inconsistência a investigar: “About” diz “Servo-powered”, enquanto a arquitetura
documentada usa Boa+Blitz/Stylo **[E](https://github.com/project-oxi/oxibrowser)**.
Licença MIT, adoção baixa na leitura **[E](https://github.com/project-oxi/oxibrowser)**.
Papel: inspiração forte de Ghost/HITL e de refs snapshot-bound; dependência de produção só
após spike com os critérios da §5 **[P]**.

### 2.5 WebViews e Rust↔JS no cliente: Wry e wasm-bindgen

**Wry** — WebView multiplataforma (Tauri): WebKitGTK no Linux, WKWebView no macOS,
WebView2 no Windows, child webviews e flag `devtools`
**[E](https://github.com/tauri-apps/wry)**. Resolve: UI desktop/mobile embutida com a
engine do SO **[P]**. Não resolve: cada SO é uma engine (fidelidade e segurança variam),
exige janela/event loop, sem CDP de automação nem isolamento de agente
**[E][P]**. Apache-2.0/MIT **[E](https://github.com/tauri-apps/wry)**. Papel: superfícies
futuras de produto (painel/cliente), nunca o Raptor **[P]**. **wasm-bindgen** — ponte
Rust↔JavaScript/Wasm (`web-sys` para DOM), com página registrando que a documentação
migrou de `rustwasm.github.io` para `wasm-bindgen.github.io`
**[E](https://rustwasm.github.io/docs/wasm-bindgen/)**. Resolve: módulos Rust dentro de
uma página do cliente (ex.: UI do stream/painel) **[P]**. Não é engine nem automação **[P]**.

## 3. Cruzamento com Rowser, fases, Human Control, 35 tools e gate da fase 6

Base atual **[C]**: fases 0–5 sobre CDP/extensão; Raptor integrado = **1 processo Chromium
headless por Raptor** (`launch_raptor`, perfil temporário, endpoint loopback), porque a
sessão da extensão (`chrome.debugger`) mediu `Not allowed` para comandos browser-level
como `Target.createBrowserContext` (P1-11) enquanto o protótipo direto provou
isolamento/proxy/407; superfície default de 35 tools/protocolo v3 intacta, tools Rowser
atrás da flag `OPENCODE_BROWSER_ROWSER_TOOLS` (default OFF).

| Fase Rowser | O que a fase exige hoje [C] | Encaixe das alternativas [P] |
|---|---|---|
| **0** CLI/docs/35 tools | Nada muda (feita) | Nenhuma troca. Wry/wasm-bindgen só em cliente futuro, sem tocar a superfície |
| **1** Raptor + Flank | Processo-por-Raptor, egresso distinto, 407, TZ/locale/UA/viewport/geo por sessão | Obscura declara `createBrowserContext` e proxy global, mas não prova egresso/407/WebRTC/DNS por contexto; Servo/Ladybird/Blitz não entregam esse aceite; Chromium atual segue sendo a única via provada |
| **2** Imprint/IDB | Cookies `Storage.*` (CHIPS/partitionKey), storage por origem, IDB explícito/parcial | Obscura lista Storage cookies e Oxi declara cookie jar CHIPS **[E]**, mas IDB/partitionKey completos não evidenciados — manter o desenho atual e medir nos spikes |
| **3** Perception + `act` | `ax_snapshot` (AXTree+bounds, sem `value`) e ação por `backendNodeId` com recheck | Servo: AX unidirecional, sem iframe/`ActionRequest` **[E]** — não substitui; Obscura: `getFullAXTree` fechado na issue #12, acionabilidade por provar **[E]**; Oxi: refs de snapshot interno **[E]**, sem CDP Accessibility na tabela **[E]**; Ladybird: AX de SO inicial **[E]**, canal de agente não evidenciado |
| **4** Flare/HumanControl | Ator nativo no mesmo pipeline render/input/Flank/pausa; WS binário+ack/crop recomendado; WebRTC adiado com gatilho | Oxi Ghost é o espelho mais útil (supervisor, época, snapshot fresco) mas sem freeze, com input sintético e sem superfície humana **[E]**; Obscura tem screencast CDP **[E]** sem lease HITL evidenciado; Servo/Ladybird poderiam hospedar input nativo via embedder, sem produto de lease/token/audit entregue **[P]** |
| **5** Vault zero-trust | `vault://`, capability/lease, fill cego, `rowser-vault`/TOTP | Nenhuma engine resolve: é control plane + relay. Credenciais próprias dos READMEs de Obscura/Oxi **não** substituem cofre/lease do Rowser **[P]** |
| **6** Engine `//content` | Só com 3 gatilhos + 1,5–2 FTE C++ + decisão do operador (P6-03); CEF avaliado antes | Servo/Ladybird/Blitz/Obscura/Oxi/CEF são candidatos a **avaliar dentro** de P6-01/P6-02 se os gatilhos dispararem — nenhum fura o gate **[C][P]** |

Relações com peças nomeadas **[C]**: `browse-cdp` browser-level permanece o driver (não
migrar para chromiumoxide/chromey agora); imprint/IDB segue parcial honesto (sem fingir
snapshot transacional); `rowser-stream`/HumanControl segue no desenho WS binário+ack da
pesquisa de stream (o Ghost do Oxi informa ownership/epoch, não o transporte);
`rowser-vault` segue independente de engine. O que **não** fazer agora: reescrever
Raptor/CDP/extensão, trocar Chromium por engine imatura em produção, ou iniciar qualquer
engine sem P6-03 **[P]**.

## 4. Recomendações P0/P1/P2, gatilhos e promoção de backend

### P0 — agora, sem troca de engine

1. **Manter** Chromium headless pinado + processo-por-Raptor + `browse-cdp` próprio +
   extensão v3/35 tools como produção-alvo das fases 0–5 **[C][P]**.
2. **chromiumoxide/chromey só referência/fallback**: comparar tipos PDL; spike atrás da
   trait `Engine` sem trocar o driver; features além do mínimo desligadas **[P]**.
3. **thirtyfour/fantoccini só conformidade**: harness WebDriver/BiDi comparando com
   `browse-bidi`/`browse-conformance` existentes, nunca caminho principal **[P]**.
4. **Desenhar já a medição P6-01** (corpus e critérios de tell CDP/headless), sem iniciar
   engine: registrar % de sessões bloqueadas e Raptors/host no orçamento **[C]**.
5. **Spikes baratos e isolados de Obscura/OxiBrowser** (§5): fetch/markdown, AX, input e
   isolamento em fixture/corpus público, sem segredos e sem relay vivo **[P]**.

### P1 — quando houver sinal medido do problema certo

1. Abrir **P6-01 formal** se qualquer termo do gatilho 2 aparecer medido: >30% das sessões
   bloqueadas por tells CDP/headless **ou** >100 Raptors/host inatingível no orçamento
   **[C]** (`ARCHITECTURE.md` §4).
2. Abrir **P6-02** com CEF obrigatoriamente no comparativo (binários, off-screen, request
   contexts, CDP/DevTools, custo de build/CI), ao lado de `//content`, Servo-embedder,
   Ladybird (BiDi/headless) e Obscura/Oxi como backends alternativos **[P]**.
3. **Servo** só vira protótipo sério quando, em versão pinada: (a) AX cobrir iframes e
   houver ação por nó; (b) passar no corpus real incluindo desafio Cloudflare (hoje o
   widget aparece e a verificação falha **[E]**); (c) termos MPL-2.0 forem aceitos **[P]**.
4. **Ladybird** só quando sair do alpha de early-adopter: crashes em queda sustentada,
   headless/BiDi estável no corpus e isolamento por Raptor provado com o compartilhamento
   de processo por origem desligado ou compensado **[P]**.
5. **Blitz/Wry/wasm-bindgen** apenas para superfícies futuras (preview no-JS, UI desktop
   do painel, lógica Wasm no cliente de stream) — nunca engine de Raptor **[P]**.

### P2 — watchlist e reavaliação periódica

- **Chromium Rust FFI**: só vale dentro de `//content` upstream após P6-03 **[P]**.
- **Obscura/OxiBrowser**: reavaliar a cada trimestre ou a cada release relevante nos
  eixos da §5 (AX acionável, Flank/emulação, proxy auth, input completo, IDB, screencast
  crop, isolamento multi-processo, licença/modelo) **[P]**.
- **Ladybird/Servo**: reavaliar quando houver release que feche os gaps nomeados **[P]**.

**Critérios objetivos de promoção de qualquer backend alternativo [P]** (todos, medidos
no mesmo corpus pinado): paridade de ação ≥95% dos nós acionáveis (mesma meta do P3-10
**[C]**); egresso distinto + 407 provados; AX sem expor `value`; drag/input do
HumanControl sem regressão de latência vs baseline; **e** (RSS −50% a paridade igual
**ou** >100 Raptors/host no orçamento — gatilho 2 já decidido **[C]**). Sem isso, o spike
não vira dependência.

## 5. Roadmap de experimentos (spikes S1–S6)

Todos isolados (worktree/`/tmp`, binário só em spike, sem segredos, sem browser vivo),
com artefato curto (tabela + decisão) em nota do vault e, se afetar fase, em
`ROADMAP.md`/`ARCHITECTURE.md` **[P]**.

| ID | Spike (barato primeiro) | Mede / critério de go-no-go |
|---|---|---|
| S1 | **Obscura fetch+CDP** em fixture local e corpus público pequeno | RSS de pico (`/proc`), startup, load; fidelidade vs Chromium pinado (DOM visível, screenshots); `getFullAXTree`/`getPartialAXTree` com `backendDOMNodeId`; aceite: paridade de leitura sem erro de desserialização **[P]** |
| S2 | **OxiBrowser fetch+Ghost** no mesmo corpus | Idem S1 + `native_observe/act`, ownership Ghost (bloqueio do agente, snapshot fresco, refs invalidadas); no-go se input/screencast não sustentar o drag de fixture **[P]** |
| S3 | **Proxy/egresso** dos dois via fixture local HTTP/HTTPS/SOCKS | IPs de egresso distintos por contexto/sessão, bypass, 407; WebRTC/DNS = limitação declarada, igual ao critério atual **[C]** |
| S4 | **Servo embedder mínimo** (servoshell/WebView) | Carrega corpus; AX via AccessKit (sem iframe/ação hoje **[E]**); desafio Cloudflare como teste explícito; só avança se §4-P1.3 for satisfeita **[P]** |
| S5 | **Ladybird alpha headless/BiDi** em VM/worktree descartável | Estabilidade (sem crash no corpus), BiDi básico, processo por origem desligável; qualquer crash recorrente = no-go até sair do alpha **[P]** |
| S6 | **Clientes CDP** (chromiumoxide vs chromey mínimo) contra Chromium pinado e contra S1 | Tempo de build dos tipos gerados, taxa de comandos, handler/backpressure; decisão só para fallback, não para trocar `browse-cdp` **[P]** |

Benchmarks a padronizar (mesmo harness): corpus versionado (fixtures locais + páginas
públicas sem login), RSS p50/p95 por sessão, startup frio, tempo até `networkidle`, nós
AX mantidos e tokens estimados pelo mesmo método do P3-09 **[C]**, round-trip de ação,
fps de screencast e CPU, e teste de kill (crash de um worker não derruba os irmãos) **[P]**.

## 6. Fontes, datas e limitações

Acesso a todas as URLs externas em **2026-12-15**, salvo indicação contrária.

| Fonte | URL | Tipo |
|---|---|---|
| Servo (home, WebView API) | https://servo.org/ | [E] primária |
| Servo 0.9.0 (2026-12-11) | https://servo.org/blog/2026/12/11/servo-0.9.0-release/ | [E] primária |
| Servo Book — acessibilidade | https://book.servo.org/design-documentation/accessibility/for-embedders.html · https://book.servo.org/design-documentation/accessibility/webview-internals.html | [E] primária |
| Servo (repo, MPL-2.0) | https://github.com/servo/servo | [E] primária |
| Ladybird outubro/2026 | https://ladybird.org/newsletter/2026-10-31/ | [E] primária |
| Ladybird novembro/2026 | https://ladybird.org/newsletter/2026-11-30/ | [E] primária |
| Blitz (beta, sem JS/localStorage/WebRTC) | https://github.com/DioxusLabs/blitz | [E] primária |
| Chromium Rust README | https://chromium.googlesource.com/chromium/src/+/main/docs/rust/README.md | [E] primária (via base64 + cruzamento local) |
| Firefox Oxidation | https://wiki.mozilla.org/Oxidation | [E] via busca (bot-wall no fetch direto) |
| chromiumoxide | https://github.com/mattsse/chromiumoxide | [E] primária |
| chromey | https://github.com/spider-rs/chromey | [E] primária |
| thirtyfour | https://github.com/stevepryde/thirtyfour | [E] primária |
| fantoccini | https://docs.rs/fantoccini/latest/fantoccini/ | [E] docs.rs via busca |
| Obscura MindStudio (2026-09-05) | https://www.mindstudio.ai/blog/obscura-headless-browser-scraping | [E] secundária |
| Obscura repo | https://github.com/h4ckf0r0day/obscura | [E] primária |
| Obscura issue #12 | https://github.com/h4ckf0r0day/obscura/issues/12 | [E] primária |
| Obscura teste secundário RSS | https://dev.to/chikitins/what-obscura-is-the-rust-headless-browser-for-ai-agents-49fc | [E] secundária |
| OxiBrowser repo | https://github.com/project-oxi/oxibrowser | [E] primária |
| OxiBrowser Ghost handoff | https://raw.githubusercontent.com/project-oxi/oxibrowser/main/docs/ghost-handoff.md | [E] primária |
| Wry | https://github.com/tauri-apps/wry | [E] primária |
| wasm-bindgen | https://rustwasm.github.io/docs/wasm-bindgen/ | [E] primária |
| CEF repo | https://github.com/chromiumembedded/cef | [E] primária (só identificação) |

Fontes locais **[C]**: `PHASE-HANDOFF.md` (tabela 0–6, gate P6-03),
ADDENDUM §7/§7.1/§7.2, `stream-research.md`, `rust-research-report.md`;
`docs/rowser/{ARCHITECTURE,ROADMAP,TOOLS,INTEGRATION,CDP-LIMITS}.md`;
vault `docs/vault/fronts/rowser/{00-INDEX,technical-nuances,business-nuances,state-2026-12-15}.md`.

**Limitações**:

- Nenhum binário foi baixado, construído ou executado: RSS, latência, paridade e AX de
  Obscura/Oxi/Servo/Ladybird **não** foram medidos; números citados são dos
  fornecedores/fontes secundárias **[P]**.
- Fetch direto de `wiki.mozilla.org/Oxidation` bloqueado por bot-wall (Anubis); conteúdo
  via busca da mesma URL **[E]**.
- README do Chromium em base64 do googlesource; leitura cruzada com pesquisa local **[C]**.
- Discrepância Obscura: tabela CDP sem Accessibility vs issue #12 fechada com
  `getFullAXTree` — só run pinado (S1) resolve **[E]**.
- Discrepância OxiBrowser: “Servo-powered” no About vs Boa+Blitz documentado **[E]**.
- Não verificado em fonte primária: estado W3C do BiDi, manutenção do fantoccini,
  política de PRs do Ladybird, crashes pós-alpha, detalhe CEF — viram spike/leitura (§5) **[P]**.
- “Chromey” tratado a partir de `spider-rs/chromey` (fork declarado do chromiumoxide) **[E]**.
