# Rowser — P6-02: CEF vs `//content` (Engine eval)

> Lane `p6-02-engine-eval`, 2026-12-15, worktree `/tmp/opencode/p6-02-engine-eval`
> (branch `p6-02-engine-eval` @ `c08f003`). Somente docs/pesquisa: nenhum código de
> produção, teste ou Cargo foi tocado; sem push/merge/deploy; sem relay vivo nem browser
> do operador; rede só para docs/artefatos públicos. Download/medição do CEF ficaram em
> `/tmp/opencode/p6-02-cef/` (nunca em `/root`) **[E]**.
>
> Marcadores: **[M]** medido nesta lane (comando/tamanho/hash no §10) · **[E]** fonte
> externa datada lida (URL/versão no §9) · **[C]** código/doc local do Rowser ·
> **[P]** proposta/julgamento (não é fato nem medição). Número sem marcador medido é
> estimativa rotulada ou não entra.
>
> **Atualização `p6-docs` (2026-12-15, Wave 1 integrada @ `b6398f3`):** esta
> avaliação segue válida (CEF medido e **recomendado**, não preterido; nenhum
> binário CEF executado). Supersessões: (i) o corpus P6-01 que o §1/§8 davam
> como pendente foi **medido** pela lane paralela — 216 sessões, 40,1%
> bloqueado, atribuição a tells **não provada** ([`P6-01-CORPUS.md`](P6-01-CORPUS.md));
> (ii) a bridge mínima do §5/§7 («não escrita aqui») foi entregue como
> hello-world `cxx` **standalone 5/5** pelo P6-04 (`engine/**`), ainda **sem**
> árvore/build Chromium; (iii) P6-05 entregou `trait Engine`+`CdpEngine`+seam
> fail-closed (17 testes). **Follow-up `p6-05b` (integrada @ `2716885`):**
> backend `Content` = host process por JSONL v1 (`HostBackend`) com
> **paridade de contrato ×`CdpEngine` e rollback provados sobre host double
> em memória** (crate 26 testes) — **sem** host CEF/Chromium real, sem
> runtime CEF medido; a recomendação CEF-primeiro desta avaliação segue
> inalterada. A tabela §12-6 vigente é a de [`P6-ENGINE.md`](P6-ENGINE.md) §7
> (item a item, com ressalvas); as tabelas §1/§7 abaixo preservam a leitura
> original da lane P6-02.

## 1. Decisão em 5 linhas

1. **CEF primeiro — e, com a evidência disponível, CEF basta como próximo passo de
   engine.** Uma distribuição pré-compilada pinada foi baixada, verificada e medida
   nesta lane (§10): o host C++ só precisa compilar o wrapper fino `libcef_dll_wrapper`
   (179 fontes, **19,0 s** medidos a 8 workers, archive de 7.042.306 B **[M]**) em vez de
   compilar o Chromium. Pela regra do [`ROADMAP.md`](ROADMAP.md) §9/P6-02 — “CEF resolve
   80% → não construir Chromium” **[C]** — **não construir fork Chromium `//content`
   agora**.
2. **Manter CDP/headless como produção das fases 1–5.** O P6-01 baseline de 1 host
   ([`P6-01-HEADLESS-TELLS.md`](P6-01-HEADLESS-TELLS.md) §4) **não** provou tell
   estrutural: os sinais vieram de launch/Flank e são mitigáveis por flag/CDP **[C]**.
   O corpus ≥200 sessões do gatilho 2 **não foi medido** nesta lane nem herdado fechado
   **[C]** ([`PF-P0-BASELINE.md`](PF-P0-BASELINE.md) §5: 1 host/1 versão, sem site
   anti-bot) **[C]**.
3. **P6-03 está registrado como diretiva do operador (2026-12-15), mas isso não satisfaz
   sozinho o §12-6.** Os 3 gatilhos do [`ARCHITECTURE.md`](ARCHITECTURE.md) §4 continuam
   sem evidência completa nesta lane: (1) requisito impossível via CDP não provado;
   (2) impacto >30% bloqueadas ou >100 Raptors/host **não medido**; (3) staffing
   ≥1 senior C++/Chromium + build/QA por ≥2 trimestres não evidenciado aqui **[C][P]**.
   Aceite formal continua sendo do operador **[C]**.
4. **Caminho recomendado para P6-04/P6-05:** `trait Engine` com `CdpEngine` atual atrás
   (paridade + rollback), `CefEngine` como segundo backend **em processo C++ hospedeiro
   separado** falando IPC/stdio com o Rust (sem acoplar fases 1–5 ao cxx), e
   `ContentEngine` apenas como stub/gatilho futuro — só vira caminho real se o CEF for
   **preterido com números** de um spike de runtime (§8) **[P]**.
5. **O §12-6 não fecha com esta lane** (§7): CEF foi avaliado e **não** preterido (foi
   recomendado), bridge `//rowser` mínima não foi escrita aqui, sem paridade
   `ContentEngine` e sem rollback provado em código. Quem fecha (ou escreve
   `PHASE-6-CONTINUE.md`) é a consolidação `p6-docs`/orquestrador **[P]**.

## 2. Gate e critérios (o que P6-02 precisa decidir)

- **Critérios §12-6** ([`ROADMAP.md`](ROADMAP.md) §12, fase 6) **[C]**: “3 gatilhos do
  `ARCHITECTURE.md` §4 satisfeitos e assinados; CEF avaliado e preterido com números;
  bridge mínima compila; `ContentEngine` com paridade de conformidade; rollback para
  `CdpEngine` provado”.
- **Gatilhos** ([`ARCHITECTURE.md`](ARCHITECTURE.md) §4, fase 6) **[C]**: (1) requisito de
  produção impossível via CDP/headless após ≥1 ciclo tentado com evidência; (2) impacto
  medido — >30% das sessões bloqueadas por tells CDP/headless **ou** >100 Raptors/host
  inatingível no orçamento; (3) ≥1 senior C++/Chromium + build/QA por ≥2 trimestres
  aprovados. Decisão do operador (P6-03).
- **Estado herdado medido** **[C]**: fases 1–5 sobre CDP/extensão, Raptor =
  1 processo Chromium headless por Raptor via `launch_raptor`, porque a sessão da extensão
  (`chrome.debugger`) mediu `Not allowed` para comandos browser-level como
  `Target.createBrowserContext` (P1-11, [`CDP-LIMITS.md`](CDP-LIMITS.md)) **[C]**.
  Superfície default de 35 tools/protocolo v3 intacta **[C]**.
- **P6-01 baseline** (1 host, Chrome 159) **[C]**: tells fortes observados
  (`navigator.webdriver=true`, UA `HeadlessChrome` no default, `screen 800×600`,
  WebGL indisponível com `--disable-gpu`, sem vozes/devices), Flank corrige UA/locale/TZ/
  viewport e introduz tells novos (brands vazios, permissões `denied` com grant de
  geolocation) — detalhe e veredito “nenhum tell provou-se estrutural” em
  [`P6-01-HEADLESS-TELLS.md`](P6-01-HEADLESS-TELLS.md) §3–§5 **[C]**.
- **Regra CEF-primeiro** **[C]**: [`ROADMAP.md`](ROADMAP.md) P6-02, risco/gatilho “CEF
  resolve 80% → não construir Chromium”; [`RUST-ENGINES.md`](RUST-ENGINES.md) §2.2/§4-P1.2
  manda o CEF obrigatoriamente ao comparativo do P6-02 (binários, off-screen, request
  contexts, CDP/DevTools, custo build/CI) **[C]**.

## 3. O que foi medido nesta lane (CEF primeiro)

Pinagem **[M][E]**: distribuição **standard** Linux x86_64
`cef_binary_156.0.35+gee5e2fa+chromium-156.0.8078.149_linux64.tar.xz`, CEF
156.0.35+gee5e2fa / Chromium 156.0.8078.149, branch CEF **8078 (Extended, suportado)**,
última modificação no índice em **2026-12-14** — um dia antes desta avaliação **[E]**
(índice `index.json` do CDN do Spotify, §10). O branch 8127/Chromium 158 existe no índice
(2026-12-03) mas a página de branches o lista como **legacy/unsupported**; o 156 Extended
recebe fixes por ~8 semanas no total (stable ~2 semanas; LTS ~9 meses), com novo branch a
cada ~4 semanas **[E]** (branches_and_building, acessado 2026-12-15, §9).

| Medição **[M]** | Valor medido | Como |
|---|---|---|
| Tarball `.tar.xz` (standard) | 537.910.176 B (≈513,0 MiB) | `stat`/`sha1sum` = `e37e9315…4983`, **igual ao SHA1 do índice** |
| Download | 7,5 s (~68 MB/s observados) | `curl` cronometrado |
| Extraído (standard completo) | 3.425.251.001 B, 1.326 arquivos (~3,2 GiB) | `du -sb`/`find` |
| `Release/libcef.so` | 1.480.954.232 B, ELF x86_64, `not stripped`, `with debug_info` | `stat`/`file` |
| `Debug/libcef.so` | 1.800.251.200 B | idem |
| Runtime Release+Resources | 1.586.704.588 B (Release 1.498.374.691 + Resources 88.329.897) | soma `os.path.getsize` |
| Recursos sem `locales/` | 1.535.423.148 B (locales = 50 MiB dos 84,2 MiB de Resources) | idem |
| `chrome-sandbox` (Release) | 31.952 B presente | `ls`/`stat` |
| Build do wrapper (sem Chromium) | **179/179 fontes `.cc` de `libcef_dll` (excl. `test/`) compilaram em 19,0 s** (g++ 12.2, `-O1 -std=c++20 -DWRAPPING_CEF_SHARED`, 8 workers); archive `libcef_dll_wrapper.a` = 7.042.306 B | compilação manual por arquivo (host **sem cmake/ninja/gtk-3-dev** — ver limites §8) |
| Requisitos declarados na distro | CMake ≥3.21, compilador C++20, GCC 10+ (Ubuntu 22.04/Debian 12 recomendados), `build-essential`; `libgtk3.0-dev` **só para o alvo `cefclient`** | `CMakeLists.txt` da distribuição pinada, cabeçalho lido **[M]** |
| `ldd` do `libcef.so` Release | resolve no host Debian 12 (glib, NSS/NSPR, X11, cairo/pango, cups, dbus, gbm, asound etc. presentes) | `ldd` **[M]** — **não** prova runtime (nenhum binário CEF foi executado) |

Estimado, **não** medido: o índice lista a distribuição `minimal` do mesmo pin em
262.448.892 B comprimidos e a `client` em 262.205.736 B **[E]** (não baixadas). O runtime
extraído mínimo esperado é ≈Release+Resources (§3) porque o `minimal` troca Debug/testes
por só Release — estimativa **[P]** a partir dos tamanhos medidos do standard, não
medição direta.

**Leitura honesta do tamanho**: o tarball é pequeno para baixar, mas o `libcef.so`
pré-compilado vem **não-stripped com debug_info (1,48 GB)** **[M]**. Distribuir esse
artefato como-is custa ~1,6 GB em disco por instalação/host (compartilhado entre Raptors
do mesmo host, não por Raptor **[P]**); `strip` é decisão de empacotamento a medir num
spike futuro — nenhum número “stripped” é afirmado aqui **[P]**.

## 4. Comparativo CEF vs `//content`

Marcadores por célula. “CEF” = distribuição pré-compilada pinada (§3/§10) salvo indicação
de branch/fonte.

| Eixo | CEF (pré-compilado pinado) | `//content` (fork Chromium próprio) |
|---|---|---|
| **Build/CI — o que compila** | Só o wrapper fino + app hospedeiro: 210 `.cc` em `libcef_dll/` na distro, 179 compilados aqui em 19,0 s / archive 7,0 MB **[M]**. Chromium chega pronto (`libcef.so`) **[E]**. | Checkout Chromium completo via `depot_tools`/`gclient` + GN/Ninja/Siso: **≥100 GB de disco livre** declarados, fetch “30 minutes on even a fast connection, and many hours on slower ones”, mirror de git-cache ~30 GB compartilhado, RAM ≥8 GB (>16 GB “highly recommended”) **[E]** (build_instructions Linux, HEAD acessado 2026-12-15). O `45–120 min` de build do [`ROADMAP.md`](ROADMAP.md) P6-04 é estimativa local **[C]**, não medição desta lane. |
| **CI disco/tempo recorrente** | Por upgrade de branch: baixar tarball (medido 7,5 s / 538 MB **[M]**), extrair, recompilar wrapper+app. Builds futuros do wrapper são incrementais; tempo adicional não medido **[M][P]**. | Repagar checkout+build por branch de Chromium: dezenas de GB de `out/`; a doc oficial manda alocar **~50–80 GB no HDD para o build** além dos ≥100 GB livres **[E]**. Heads com cache remoto (Siso/REAPI) aceleram, mas exigem backend próprio — “prepare its own backend” **[E]**. |
| **Toolchain** | CMake ≥3.21 + C++20 + GCC 10+/Ninja ou Makefiles na distro pinada **[M]**; `libgtk3.0-dev` só `cefclient` **[M]**. Este host não tem cmake/ninja/gtk-dev: build completo `cefsimple/cefclient` **não medido** (§8) **[M]**. | `depot_tools` (git+Python 3.11), `install-build-deps.sh`, GN + Siso/Ninja, **clang como único compilador oficialmente suportado** no Linux **[E]** (build_instructions, HEAD 2026-12-15); hooks `gclient runhooks` baixam binários adicionais **[E]**. |
| **FTE/manutenção** | Nenhum chocante novo de Chromium: manutenção = pin de branch suportado + upgrade/teste por branch (~4 semanas/cadência de branch novo **[E]**) + wrapper/app próprios. **Nenhum FTE afirmado** — não foi medido; esforço se concentra em integração CEF↔Rust e suíte de conformidade **[P]**. | Gate exige **≥1 senior C++/Chromium + build/QA por ≥2 trimestres aprovados** **[C]** ([`ARCHITECTURE.md`](ARCHITECTURE.md) §4); [`RUST-ENGINES.md`](RUST-ENGINES.md) §1.1 resume o custo de engine própria como **1,5–2 FTE C++** **[C]**. Rebase contínuo sobre o master Chromium é trabalho permanente **[P]**. |
| **Binário/distribuição** | 1 `libcef.so` + `icudtl.dat` + `v8_context_snapshot.bin` (obrigatórios) + paks/locales opcionais, layout ao lado do executável **[E]** (README.txt da distro) e medidos em §3 **[M]**. Binários são standalone: “do not require the download of CEF or Chromium source code” **[E]** (repo CEF). | Você empacota o binário Chromium/`//rowser` resultante + recursos; tamanho de release **não medido** nesta lane. O custo conhecido é o de build (50–80 GB de `out/` **[E]**), não o do artefato final **[P]**. |
| **Licença/notices** | CEF **BSD-3-Clause**: `LICENSE.txt` da distro (Copyright 2008–2020 Marshall Greenblatt, portions Google) lido **[M]**; condições de redistribuição no README.txt: incluir `LICENSE.txt` e créditos (`CREDITS.html`, 5.299.626 B medidos **[M]**, ou `about:credits`/`about:license`) **[E]**. Terceiros sob licenças mistas — auditoria de notices obrigatória antes de distribuir **[C]** ([`RUST-ENGINES.md`](RUST-ENGINES.md) §1.3 nota). | Chromium BSD-3 no projeto com `third_party/` de licenças mistas **[C]**; mesma auditoria de notices/NOTICE, acrescida das suas patches **[P]**. Nenhuma conclusão jurídica é afirmada aqui **[P]**. |
| **Off-screen/HumanControl** | Suportado de fábrica: `CefWindowInfo::SetAsWindowless` + `CefRenderHandler::OnPaint` entrega regiões invalidadas + pixel buffer; input por `SendMouse/Key/Touch…` do host **[E]** (general_usage). **Ressalva oficial**: off-screen “does not currently support accelerated compositing so performance may suffer” **[E]**. A11y windowless = TreeOnly (`kAccessibilityModeWebContentsOnly`) via `CefAccessibilityHandler` **[E]** (header pinado). | Total: embedder desenha/apresenta como quiser via `//content` (`WebContentsView`/`RenderWidgetHostView` são fronteira pública do embedder **[E]**, content/public README). Custo é implementar toda a superfície que o CEF já entrega **[P]**. |
| **Request contexts / perfil** | `CefRequestContext::CreateContext(settings, handler)`; **browsers com contextos diferentes nunca compartilham render process**; mesmo contexto pode compartilhar **[E]** (header pinado, `cef_request_context.h:94-107` lido **[M]**). `cache_path` vazio ⇒ modo incognito em memória; senão deve ser filho de `root_cache_path` **[E]** (header). **Armadilha**: em single-process todos compartilham o 1º contexto e os demais são ignorados **[E]**. | `content::BrowserContext` é “the context needed for a browsing session” (UI thread), com `GetStoragePartition(SiteInstance/config/url)`, `GetPath()`, off-the-record e `PermissionController` por contexto **[E]** (browser_context.h HEAD, lido 2026-12-15). Isolamento mais fino (partitions por site/config), ao custo de implementar o embedder inteiro **[P]**. |
| **DevTools/CDP** | **In-process, sem porta**: `SendDevToolsMessage`/`ExecuteDevToolsMethod`/`AddDevToolsMessageObserver` — “does not require an active DevTools front-end or remote-debugging session” **[E]** (header pinado §10). Remoto opcional via `CefSettings.remote_debugging_port` (1024–65535) **[E]**. Ou seja: AX/Storage/Input/Emulation/Screencast do CDP atual seguem alcançáveis **pelo mesmo protocolo**, sem websocket de loopback **[P]**. | CDP continua disponível (é Chrome), mas a vantagem seria contornar limites do caminho extensão/relay — que o Raptor browser-level já contorna lançando processo próprio **[C]** ([`CDP-LIMITS.md`](CDP-LIMITS.md) §4). Nenhum requisito atual exige CDP “de dentro” do processo **[P]**. |
| **Sandbox** | `chrome-sandbox` presente na distro (31.952 B **[M]**); `CefSettings.no_sandbox` existe e é configurável por `--no-sandbox` **[E]** (header) — **manter desligado em produção** é regra nossa **[P]**, alinhada ao gate “sem `--no-sandbox` fora de harness” **[C]**. Sandbox em container/userns não foi exercitado aqui **[M]** (AppArmor/userns quebra sandbox também em build Chromium dev **[E]**). | Mesmo sandbox Chromium; embedder/fork é responsável por ligá-lo e empacotar o helper **[P]**. |
| **Processo** | Multi-processo Chromium padrão (browser + render por origem/site, GPU etc. conforme modelo) **[E]** (general_usage, “Processes”); hospedeiro decide executável único vs `browser_subprocess_path` **[E]**. 1 host CEF pode servir vários Raptors se cada Raptor = 1 `CefRequestContext` — **mas proxy/egresso por contexto é o limite** (abaixo) **[P]**. | Multi-processo idem, com controle total do modelo; é exatamente o custo de implementar `ContentBrowserClient`/`ContentRendererClient` etc. em `//rowser` **[P]**. |
| **Geolocation/Flank** | Via DevTools `Emulation.setGeolocationOverride` (mesmo CDP de hoje) e/ou `CefPermissionHandler` para prompts **[E]** (headers pinados: `OnRequestMediaAccessPermission`/`OnDismissPermissionPrompt`; prompt genérico via `CefPermissionPromptCallback`). Não exercitado em runtime **[M]**. Ressalva: o baseline Rowser mediu que grant de geolocation via `Browser.grantPermissions` derruba outras permissões para `denied` **[C]** (P6-01 §5) — qualquer backend precisa re-medir isso. | `BrowserContext::GetPermissionController()` + `GetPermissionControllerDelegate()` do embedder por contexto **[E]** (browser_context.h); controle fino por sessão sem passar por CDP, ao custo do fork **[P]**. |
| **Proxy/egresso** | **Por processo/app, não por request context descoberto**: “Proxy settings are configured in CEF3 using the same command-line flags as Google Chrome” (`--proxy-server[=scheme://host:port]`, `--no-proxy-server`…) **[E]** (general_usage §Proxy Resolution). Auth 407 via `CefRequestHandler::GetAuthCredentials` → `CefAuthCallback::Continue(user,pass)` **[E]** (headers pinados). ⇒ egresso distinto por Raptor exige **1 processo CEF por Raptor** (como hoje) ou camada de roteamento própria; vários contextos num host só compartilham o mesmo proxy **[P]**. | `StoragePartition::GetNetworkContext()` (`network::mojom::NetworkContext`) por partição **[E]** (storage_partition_impl via busca, 2026-12-15): proxy por NetworkContext é desenhável no embedder — vantagem teórica do fork, não necessidade provada **[P]**. |
| **Segurança / supply-chain** | Artefato de terceiro (CDN do Spotify/CEF): SHA1 do índice confere **[M]**, mas **nenhuma assinatura foi verificada** nesta lane — tratar download como artefato não-assinado até pin+hash locais **[P]**. CVEs de Chromium afetam CEF na mesma versão; “there may be a delay between Chromium release announcements and CEF builds” **[E]** (README do repo); sem lista separada de segurança — acompanhar Chrome Releases **[E]**. Branches suportados com refresh datado (156 Extended até 2027-01-04) **[E]**. | Você recompila e distribui os fixes: upstream publica, mas rebase+build+QA são seus; supply-chain = `depot_tools`/`gclient` hooks, toolchain hermético e seus patches **[E][P]**. Maior controle, maior obrigação operacional **[P]**. |
| **Maturidade** | Projeto de **2008**, “over 100 million installed instances” declarados **[E]** (README/general_usage, acessados 2026-12-15); APIs estáveis isolam o hospedeiro de Blink **[E]**; releases por branch de Chromium com binários **[E]**. GitHub ~4,9k stars no snapshot de acesso **[E]** — número de vitrine, não evidência de qualidade **[P]**. | `//content/public` é a fronteira documentada do módulo de conteúdo para embedders (interfaces/enums, sem classes concretas fora `test`) **[E]** (content/public README, HEAD 2026-12-15) — API madura, mas construir o embedder/fork é o projeto inteiro **[P]**. |
| **Rust/FFI** | App hospedeiro C++ + wrapper (`libcef_dll_wrapper`, o que compilou em 19 s **[M]**). Rust entra **fora** do processo Chromium (IPC/stdio/UDS com o host C++) ou via FFI host↔wrapper confinado ao crate hospedeiro — fases 1–5 **não** linkam cxx **[P]** (regra do contrato/Wave 1 **[C]**). | Rust in-tree é “just another tool”, ponte padrão **cxx**, Crubit para C++→Rust (com limitações), Mojo como alternativa sem interop direta, gtest via `rust_gtest_interop` (sem `#[cfg(test)]` no modelo comum), `unsafe` opt-in por target GN, features instáveis exigem aprovação do time **[E]** (docs/rust/README.md, HEAD 2026-12-15). Ou seja: Rust dentro do Chromium **não** dispensa o fork C++ `//content` **[C]** (`RUST-ENGINES.md` §2.2). |

## 5. Encaixe com as fases 1–5 do Rowser e com a `trait Engine`

Base atual **[C]**: CDP browser-level (`browse-cdp`), processo-por-Raptor, extensão v3
(35 tools default), `rowser-raptor`/`rowser-pack`/`rowser-stream`/`rowser-vault`
independentes de engine. Nenhuma fase 1–5 exige `//content` por evidência atual **[C]**.

| Fase | Exige hoje | CEF encaixa? | `//content` acrescentaria |
|---|---|---|---|
| **1 Raptor+Flank** | Processo/contexto isolado, proxy+407 por Raptor, TZ/locale/UA/viewport/geo por sessão **[C]** | Contextos isolados por `CefRequestContext` **[E]**; **proxy é global do processo** **[E]** ⇒ manter **1 processo CEF por Raptor** para egresso distinto, ou provar roteamento por contexto num spike. TZ/locale/geo via DevTools in-process (a revalidar) **[P]** | Proxy por `NetworkContext`/partition desenhável **[E]**; nenhum aceite atual prova precisar disso **[P]** |
| **2 Imprint/IDB** | Cookies `Storage.*` CHIPS, storage por origem; IDB real = `PartialCapture` honesto **[C]** | `cache_path` por contexto persiste perfil em disco **[E]**; cópia de perfil parado segue sendo a via de IDB — **não** prometer snapshot transacional de IDB via CEF **[P]** | `StoragePartition` nativo idem: fronteira limpa, mesmo problema de snapshot **[P]** |
| **3 Perception** | `ax_snapshot` AXTree+bounds sem `value`, `act` por `backendNodeId` **[C]** | Mesmo CDP via `SendDevToolsMessage` in-process **[E]**; a11y windowless TreeOnly entrega a árvore ao handler **[E]**. A ação por nó continua CDP DOM **[P]** | `ui::AXTreeUpdate` in-process citado como gap futuro **[C]** (ARCH §2) — ganho só se CDP virar gargalo medido **[P]** |
| **4 Flare/HumanControl** | Ator nativo no mesmo pipeline render/input; lease/pausa por Raptor **[C]** | Off-screen `OnPaint` + `SendMouse/Key/Touch` do host **[E]** sustenta HITL; **sem compositing acelerado** ⇒ latência/fps a medir **[E][P]**. Lease/gating seguem no Rust **[P]** | Framebuffer/input E2E nativo **[C]** — mesmo desenho, custo do fork **[P]** |
| **5 Vault** | `vault://`, capability/lease, fill cego, `rowser-vault` **[C]** | **Independente de engine**: nenhuma callback CEF toca segredo; cuidado com `log_file`/`log_severity` do `CefSettings` **[E]** (nunca logar valor) **[P]** | Idem **[P]** |

**`trait Engine` (P6-05)** **[P]** — desenho que esta avaliação recomenda desenhar/implementar
nas lanes donas (fora do escopo desta lane):
`CdpEngine` (atual, continua default) · `CefEngine` (hospedeiro C++ CEF pinado atrás de
IPC; request context = Raptor; proxy global por processo ⇒ 1 processo/Raptor, igual ao
fallback 1a de hoje) · `ContentEngine` (stub atrás da trait; só sai do stub se o CEF for
preterido com números de runtime). Rollback = flag/config volta para `CdpEngine` sem tocar
fases 1–5 — é exatamente o aceite “rollback para `CdpEngine` provado” do §12-6, a provar
na lane `p6-05b`, **não** provado aqui **[P]**.

## 6. Spikes S1–S6 reaproveitados (sem repetir pesquisa) **[C]**

De [`RUST-ENGINES.md`](RUST-ENGINES.md) §5 e [`P6-01-HEADLESS-TELLS.md`](P6-01-HEADLESS-TELLS.md)
§8 — **nenhum executado nesta lane** (lane só docs + medição de artefato CEF):

| ID | Candidato | Mede / go-no-go (resumo) | Estado |
|---|---|---|---|
| S1 | Obscura (V8 Rust + CDP) | RSS/startup/fidelidade vs Chromium pinado; `getFullAXTree`/`getPartialAXTree` com `backendDOMNodeId`; `createBrowserContext`. Go = paridade de leitura sem erro | Futuro, só com gatilho/corpus **[C]** |
| S2 | OxiBrowser (Boa/Blitz + CDP, Ghost) | Idem S1 + `native_observe/act`, ownership Ghost (bloqueio, snapshot fresco, refs invalidadas); no-go se input/screencast não sustentar drag | Futuro **[C]** |
| S3 | Proxy/egresso Obscura/Oxi | Fixture HTTP/HTTPS/SOCKS: egresso distinto por contexto, bypass, 407; WebRTC/DNS = limitação declarada | Futuro; para CEF vira o spike análogo §8 **[P]** |
| S4 | Servo embedder mínimo | AX via AccessKit (hoje sem iframe/`ActionRequest`); desafio Cloudflare explícito; MPL-2.0 | Futuro, critérios §4-P1.3 de RUST-ENGINES **[C]** |
| S5 | Ladybird alpha headless/BiDi | Estabilidade no corpus (crash recorrente = no-go até sair do alpha), processo-por-origem desligável | Futuro **[C]** |
| S6 | chromiumoxide vs chromey (clientes CDP) | Build dos tipos gerados, taxa, backpressure; decisão só para fallback atrás da trait | Futuro **[C]** |

Harness padronizado herdado **[C]** (P6-01 §8-§9): mesmo corpus versionado, RSS p50/p95,
startup frio, `networkidle`, nós AX, tokens P3-09, round-trip de ação, fps/CPU, teste de
kill. Promoção de qualquer backend alternativo exige infraestrutura já escrita em
RUST-ENGINES §4/P6-01 §9: paridade de ação ≥95%, egresso+407, AX sem `value`, sem
regressão HumanControl, **e** RSS −50% ou >100 Raptors/host **[C]**.

O **spike CEF de runtime** (equivalente a S1/S3 para este backend) **não** está em
S1–S6 — ele é a continuação natural do P6-02 e está especificado em §8 **[P]**.

## 7. Recomendação para P6-03/P6-04/P6-05 e estado do §12-6

- **P6-03**: go do operador **registrado** na diretiva de 2026-12-15 **[C]**
  (PHASE-6-HANDOFF §2). Registrar em docs não transforma os gatilhos 1–3 em fatos:
  gatilho 2 segue sem corpus ≥200, gatilho 1 sem requisito impossível provado, gatilho 3
  sem evidência de staffing nesta lane **[P]**. Não declarar aceite formal do operador.
- **P6-04**: se o scaffold `//rowser`+cxx for o artefato, que ele seja **descartável/
  isolado** e não o caminho de produção. O caminho de produção recomendado é o
  hospedeiro CEF mínimo (app C++ + `libcef_dll_wrapper` pinado §3) atrás da trait —
  é o que compila em segundos medidos **[M]**, contra ≥100 GB/30 min de fetch só para
  começar um fork **[E]**. Critério “CEF resolve 80% → não construir Chromium”
  **[C]** está atendido no papel (off-screen, contextos, DevTools in-process, sandbox,
  proxy global com 407 — §4); falta provar em runtime (§8) **[P]**.
- **P6-05**: `trait Engine` + `CdpEngine` + suíte de conformidade primeiro;
  `CefEngine` segundo (processo separado, fronteira IPC); `ContentEngine` stub.
  Rollback por flag/config para `CdpEngine` é o teste de aceite — sem acoplar fases
  1–5 ao cxx **[C][P]**.
- **Manter CDP/headless** continua sendo a recomendação de produção até o corpus
  P6-01 medir o gatilho 2 e o spike CEF de runtime medir RSS/contextos/proxy (§8) **[P]**.

**§12-6 item a item, honestamente** **[P]**:

| Critério §12 fase 6 **[C]** | Estado ao fim desta lane |
|---|---|
| 3 gatilhos §4 satisfeitos e assinados | **Não**: P6-03 registrado **[C]**, gatilhos 1–3 sem evidência completa (§1.3) |
| CEF avaliado e preterido com números | **Não pela letra**: CEF **avaliado com números e recomendado**, não preterido. Se a consolidação `p6-docs` adotar CEF, registrar a interpretação (intenção cumprida) ou emendar o critério — não fingir “preterido” **[P]** |
| Bridge mínima compila | **Não** (`//rowser`/cxx não escritos aqui). O que compilou medido é o wrapper CEF (179/179, 19,0 s) **[M]** — não conta como bridge Rowser |
| `ContentEngine` com paridade | **Não** (stub futuro atrás da trait) |
| Rollback para `CdpEngine` provado | **Não** (desenho em §5; prova é da lane p6-05b) |

Logo: **Fase 6 não está fechada por esta lane.** Se as Wave 1/2 não fecharem os itens
acima, o desfecho honesto é `PHASE-6-CONTINUE.md` com gaps, conforme o handoff **[C]**.

## 8. Limitações, gaps e próximo passo concreto

**Não medido nesta lane** (não inventar):
- Nenhum binário CEF/Chromium `//content` foi executado: sem RSS por contexto/Raptor,
  sem prova de isolamento de cookies/storage entre `CefRequestContext`s, sem 407 fim-a-fim,
  sem `Emulation` TZ/locale/geo via DevTools do CEF, sem `OnPaint`/HITL, sem tells do
  CEF windowless vs headless Chrome 159 **[M]** (o que há é header/doc pinado **[E]**).
- Build CEF completo (`cefsimple`/`cefclient` via CMake) **inviável no host**:
  sem `cmake`, `ninja`, `pkg-config` nem `libgtk-3-dev` **[M]** (`which`/`pkg-config`
  vazios, gcc 12.2 presente). O que compilou foi o wrapper manual com a define do
  CMake (`-DWRAPPING_CEF_SHARED`) — tempo/disco do app CEF real via CMake ficam para o
  spike, com toolchain instalado **[M][P]**.
- Nenhum checkout/build Chromium foi tentado (fora de escopo/tempo; requisitos oficiais
  em §4 **[E]**). Nenhum número stripped de `libcef.so`, nenhum FTE CEF, nenhuma
  latência de off-screen.
- Corpus P6-01 ≥200 sessões e % de bloqueio/tells por host: **pendentes** (lane
  `p6-01-tells`), sem o que o gatilho 2 não se decide **[C]**.

**Spike CEF de runtime proposto (próximo passo, lane própria)** **[P]**: instalar
toolchain da distro (CMake ≥3.21, C++20, Ninja, `libgtk-3-dev` só se `cefclient`),
pinando a mesma versão §3 com SHA1 conferido; construir 1 hospedeiro off-screen mínimo;
medir com fixture local (sem relay vivo, sem segredo): (a) 2 request contexts isolados
(cookie/localStorage não vazam; contextos diferentes ⇒ renderers diferentes);
(b) proxy por processo com egresso distinto + 407 via `GetAuthCredentials`;
(c) `SendDevToolsMessage`: `Accessibility.getFullAXTree` acionável, `Emulation` geo/TZ;
(d) RSS p50/p95 por contexto e `OnPaint` fps; (e) sonda de tells do P6-01 no mesmo
binário. Go/no-go pelos critérios de promoção de §6 **[P]**.

## 9. Fontes (todas acessadas em 2026-12-15, salvo data do artefato)

| Fonte | Versão/data | URL |
|---|---|---|
| CEF índice de builds (pin, tamanhos, SHA1, datas) | branch 8078, 2026-12-14 | https://cef-builds.spotifycdn.com/index.json (via https://cef-builds.spotifycdn.com/index.html) |
| CEF repo (introdução, binários standalone, segurança/atraso pós-Chromium) | master acessado 2026-12-15 | https://github.com/chromiumembedded/cef |
| CEF Branches and Building (suporte 156 Extended/150 LTS/160 Beta, cadência ~4 sem, requisitos Linux) | acessado 2026-12-15 | https://chromiumembedded.github.io/cef/branches_and_building |
| CEF General Usage (off-screen, processos, proxy por command-line) | acessado 2026-12-15 | https://chromiumembedded.github.io/cef/general_usage |
| CEF headers pinados na distro (§10): `cef_request_context.h`, `cef_browser.h`, `cef_permission_handler.h`, `cef_auth_callback.h`, `cef_types.h` (no artefato local) | CEF 156.0.35+gee5e2fa, Chromium 156.0.8078.149 | headers dentro do tarball; API docs: https://cef-builds.spotifycdn.com/docs/stable.html |
| Chromium Linux build_instructions (≥100 GB, ~50–80 GB build, fetch ~30 min, RAM, git-cache ~30 GB, clang) | HEAD acessado 2026-12-15 | https://chromium.googlesource.com/chromium/src/+/HEAD/docs/linux/build_instructions.md |
| Chromium Rust README (cxx/Crubit/Mojo, gtest, unsafe opt-in, features instáveis) | HEAD acessado 2026-12-15 | https://chromium.googlesource.com/chromium/src/+/HEAD/docs/rust/README.md |
| Chromium content/public README (fronteira do embedder) + browser_context.h (BrowserContext/StoragePartition/PermissionController) | HEAD acessado 2026-12-15 | https://chromium.googlesource.com/chromium/src/+/HEAD/content/public/README.md · https://chromium.googlesource.com/chromium/src/+/HEAD/content/public/browser/browser_context.h |

Fontes locais **[C]**: [`ARCHITECTURE.md`](ARCHITECTURE.md) §4 ·
[`ROADMAP.md`](ROADMAP.md) §9/P6-02/§12-6 · [`RUST-ENGINES.md`](RUST-ENGINES.md) ·
[`P6-01-HEADLESS-TELLS.md`](P6-01-HEADLESS-TELLS.md) ·
[`CDP-LIMITS.md`](CDP-LIMITS.md) · [`PF-P0-BASELINE.md`](PF-P0-BASELINE.md) ·
handoff `PHASE-6-HANDOFF.md` (registra P6-03 e waves).

## 10. Apêndice de medição (reproduzível, só em `/tmp/opencode/p6-02-cef/`)

```bash
mkdir -p /tmp/opencode/p6-02-cef
curl -fsSL -o /tmp/opencode/p6-02-cef/index.json https://cef-builds.spotifycdn.com/index.json
cd /tmp/opencode/p6-02-cef
time curl -fSL -o cef_binary_156.0.35+gee5e2fa+chromium-156.0.8078.149_linux64.tar.xz \
  "https://cef-builds.spotifycdn.com/cef_binary_156.0.35%2Bgee5e2fa%2Bchromium-156.0.8078.149_linux64.tar.xz"
sha1sum cef_binary_156.0.35+gee5e2fa+chromium-156.0.8078.149_linux64.tar.xz
# e37e931597d23c1229b7fcd75708234075c54983  (= SHA1 do index.json p/ este arquivo)
tar -xJf cef_binary_156.0.35+gee5e2fa+chromium-156.0.8078.149_linux64.tar.xz   # ~37,7 s
du -sb cef_binary_156.0.35+gee5e2fa+chromium-156.0.8078.149_linux64            # 3425251001
find cef_binary_156.0.35+gee5e2fa+chromium-156.0.8078.149_linux64 -type f | wc -l  # 1326
stat -c '%s %n' cef_binary_*/Release/libcef.so cef_binary_*/Debug/libcef.so   # 1480954232 / 1800251200
file cef_binary_*/Release/libcef.so   # ELF 64-bit, not stripped, with debug_info
ldd  cef_binary_*/Release/libcef.so   # resolve no host (libs listadas na §3)
head -120 cef_binary_*/CMakeLists.txt # requisitos: CMake>=3.21, C++20, GCC10+, gtk3 só cefclient
cat cef_binary_*/LICENSE.txt cef_binary_*/README.txt  # BSD-3 + redistribuição/notices
```

Build do wrapper (manual, sem CMake — host sem cmake/ninja/gtk-dev):
179 fontes `.cc` de `libcef_dll/` excluindo `test/`, compiladas com
`g++ -std=c++20 -O1 -DWRAPPING_CEF_SHARED -I<distro>` a 8 workers em **19,0 s**,
objetos ≈6,6 MiB, `ar rcs libcef_dll_wrapper.a` = **7.042.306 B** **[M]**.
Sem a define, os headers param com “This file can be included wrapper-side only” —
foi assim que a define do CMake foi confirmada na distro **[M]**. Nenhum binário CEF
foi linkado/executado; `cefsimple`/`cefclient` ficam para o spike de §8 **[M]**.
