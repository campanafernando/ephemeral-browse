# Rowser — P6-01: matriz de detecção em corpus de sessões Raptor + capacidade Raptors/host

> Medido em 2026-12-15 na lane `p6-01-tells` (worktree `/tmp/opencode/p6-01-tells`, branch
> `p6-01-tells` @ `c08f003`, Chrome for Testing `159.0.8154.59` headless pinado via
> `launch_raptor`). Complementa [`P6-01-HEADLESS-TELLS.md`](P6-01-HEADLESS-TELLS.md) (baseline de
> 1 página nas superfícies de tell): este doc mede **sessões reais** num corpus e o **custo por
> Raptor**. Não abre P6-03 nem declara aceite; o go/no-go é do operador.
>
> Marcadores: **[E]** medido nesta execução · **[C]** lido no código/docs local · **[P]** leitura,
> proposta ou estimativa (não é fato nem medição).
>
> **Atualização `p6-docs` (2026-12-15):** o **P6-03 foi registrado** pela diretiva
> do operador de ~21:25 UTC (go para executar a Fase 6), sem alterar a leitura
> do §7 — atribuição do bloqueio a tells **não provada** (egresso único) e
> >100 Raptors/host não demonstrado (cgroup de pids) ⇒ gatilho 2 **indefinido**,
> não satisfeito; aceite formal continua do operador. Consolidação em
> [`P6-ENGINE.md`](P6-ENGINE.md) §2/§7.

## 1. Objetivo e gate

O gatilho 2 do [`ARCHITECTURE.md`](ARCHITECTURE.md) §4 ([`ROADMAP.md`](ROADMAP.md) §9, P6-01) tem
dois termos: **>30% das sessões bloqueadas por tells CDP/headless** ou **>100 Raptors/host
inatingível no orçamento** [C]. Este doc mede os dois com números reproduzíveis e separa o que foi
medido do que não pode ser atribuído.

## 2. Metodologia

- **Sessão** = 1 Raptor novo (`launch_raptor_typed`: processo headless próprio, perfil temporário
  0700, DevTools loopback) + 1 aba + 1 navegação para 1 URL + 1 sonda. Nada de relay vivo, extensão
  ou browser do operador [C].
- **Sonda** (`PROBE` em `rust/crates/browse-cdp/tests/detection_matrix.rs`): uma IIFE async via
  `TabDriver::evaluate`, com cada acesso a Web API em `try/catch`. Devolve: `href`, `title`,
  `status` (Navigation Timing `responseStatus`), `redirects` (`redirectCount`), texto visível
  (4 KB, lowercase), `scripts[].src`, `iframes[].src`, ids de elementos e os tells
  (`webdriver`, UA, `languages`, hardware, `userAgentData`, plugins, `window.chrome`,
  permissões, window/screen, WebGL, timezone, descritor de `console.debug`) [E].
- **Classificação em Rust** (não na página): `blocked` = status HTTP 403/429/503 **ou** marcador de
  challenge visível (título/texto/script/iframe/id das listas `TITLE_MARKERS`,
  `TEXT_MARKERS`, `RESOURCE_MARKERS`); `ok` = status 2xx/3xx sem marcador; `inconclusive` =
  sem status e sem marcador (erro/timeout). `% bloqueado` = `blocked / (blocked + ok)`,
  `inconclusive` reportado à parte e nunca contado como bloqueio [C].
- **Corpus fixo** (Chrome/versão/Flank fixados): fixtures locais em `127.0.0.1` com expectativa
  determinística + 31 páginas públicas sem login (`PUBLIC_CORPUS`), 6 repetições default cada,
  mais 8 URLs num Flank só de `timezone`/`locale`/`viewport` (sem override de UA, que introduz
  tells próprios) × 2 repetições [E].
- **Capacidade**: ondas de Raptors simultâneos `1,2,4` (env `BROWSE_TEST_CAPACITY_LEVELS`), PSS
  (`smaps_rollup`) somado na árvore de processos de cada Raptor, startup por launch, e shutdown
  com asserção de que cada pid sumiu. Um guard de `pids.current` evita estourar o cgroup de pids
  compartilhado do container [E].
- **Reprodutibilidade** (env do gate):

```bash
cd rust
export PATH=/root/.cargo/bin:$PATH CARGO_HOME=/root/.cargo RUSTUP_HOME=/root/.rustup \
       CARGO_TARGET_DIR=/tmp/opencode/target-p6-01-tells CARGO_BUILD_JOBS=2 \
       HOME=/tmp/opencode/home-p6-01-tells TMPDIR=/tmp/opencode \
       OPENCODE_BROWSER_CHROME=/tmp/opencode/chrome/chrome-linux64/chrome \
       BROWSE_TEST_CHROME=/tmp/opencode/chrome/chrome-linux64/chrome \
       BROWSE_TEST_CORPUS_JSONL=/tmp/opencode/p6-01-tells-logs/corpus.jsonl
cargo test -p browse-cdp --test detection_matrix --locked -- --test-threads=1
```

## 3. Corpus

Fixtures (`serve_fixtures`, loopback real, default e Flank; 14 sessões) e expectativa que o
classificador tem de cumprir [E]:

| Rota | Resposta | Classificação esperada | Medido |
|---|---|---|---|
| `/ok` | 200 página simples | `ok` | `ok` ×2 |
| `/challenge` | 200 título “Just a moment…”, script `/cdn-cgi/challenge-platform/…`, `#challenge-form` | `blocked` | `blocked` ×2 |
| `/iframe-challenge` | 200 título “Human verification” + iframe | `blocked` | `blocked` ×2 |
| `/status/403` | 403 | `blocked` | `blocked` ×2 |
| `/status/429` | 429 + `retry-after` | `blocked` | `blocked` ×2 |
| `/redirect` | 302 → `/ok` | `ok` | `ok` ×2 |
| `/redirect-challenge` | 302 → `/challenge` | `blocked` | `blocked` ×2 |

Público (sem login, sem interação, sem resolver captcha): `example.com`, `example.org`,
`httpbin.org/html`, `httpbin.org/status/403`, `httpbin.org/status/429`, `wikipedia.org`,
`developer.mozilla.org`, `rust-lang.org`, `crates.io`, `github.com`, `cloudflare.com`,
`bot.sannysoft.com`, `browserleaks.com`, `nowsecure.nl`, `google.com`, `duckduckgo.com`,
`bing.com`, `stackoverflow.com`, `news.ycombinator.com`, `reddit.com`, `amazon.com`,
`zillow.com`, `ticketmaster.com`, `datadome.co`, `akamai.com`, `imperva.com`, `hcaptcha.com`,
`paypal.com`, `ebay.com`, `walmart.com`, `target.com` [E].

**Total: 216 sessões** (14 fixtures + 202 públicas: 186 default + 16 Flank) [E]. Tempo total da
suíte de corpus: 264,5 s (~1,22 s/sessão) [E].

## 4. Resultados do corpus

### 4.1 Totais

| Métrica | Valor |
|---|---|
| Sessões públicas | 202 (186 default, 16 Flank) |
| `ok` | 121 |
| `blocked` | 81 |
| `inconclusive` | 0 |
| **% bloqueado (público)** | **40,1%** |
| % bloqueado default | 40,9% (76/186) |
| % bloqueado Flank | 31,2% (5/16) |
| Status HTTP público | 200: 141 · 202: 1 · 403: 54 · 429: 6 |

[E] Os 21 bloqueios com status 200/202 são challenges/captchas servidos como página normal
(marcadores §4.2), não erro HTTP.

### 4.2 Famílias de challenge observadas (marcadores que dispararam)

| Marcador | Sessões |
|---|---|
| `resource:px-captcha` (PerimeterX/HUMAN) | 14 |
| `resource:challenges.cloudflare.com` | 8 |
| `title:just a moment` + `resource:cdn-cgi/challenge-platform` (Cloudflare) | 6 |
| `resource:captcha-delivery.com` (DataDome) | 6 |
| `title:captcha` / `resource:hcaptcha.com/captcha` (hCaptcha) | 6 / 6 |
| `title/text:access denied` | 6 |
| `resource:awswaf.com` (AWS WAF) | 1 |
| iframes de captcha | `newassets.hcaptcha.com` 12 · `geo.captcha-delivery.com` 6 |

[E] São vendors anti-bot reais reagindo ao Raptor; nenhum captcha foi resolvido.

### 4.3 Por site (n = sessões; % = bloqueado/(ok+bloqueado))

| 100% bloqueado (n) | Parcial | 0% bloqueado |
|---|---|---|
| nowsecure.nl (8), zillow.com (8), httpbin 403 (6), httpbin 429 (6), stackoverflow.com (6), ticketmaster.com (6), datadome.co (6), akamai.com (6), hcaptcha.com (6), paypal.com (6), ebay.com (6), target.com (6) | reddit.com 66,7% (4/6), amazon.com 12,5% (1/8) | example.com (8), example.org (6), httpbin/html (6), wikipedia.org (6), developer.mozilla.org (6), rust-lang.org (6), crates.io (6), github.com (8), cloudflare.com (8), bot.sannysoft.com (8), browserleaks.com (6), google.com (8), duckduckgo.com (6), bing.com (6), news.ycombinator.com (6), imperva.com (6), walmart.com (6) |

[E] Contraste importante: `cloudflare.com`, `google.com`, `github.com` e `imperva.com` servem o
Raptor headless normalmente, enquanto `nowsecure.nl` (Cloudflare challenge) e `zillow.com`
(PerimeterX) bloqueiam 100% — o bloqueio é política do site/reputação, não uma propriedade
uniforme do headless.

### 4.4 Tells medidos (202 sessões públicas)

| Tell | Valor medido | Sessões |
|---|---|---|
| `navigator.webdriver` | `true` | 202/202 |
| UA contém `HeadlessChrome` | `true` | 202/202 |
| `screen.width×height` | 800×600 | 202/202 |
| WebGL disponível | `false` (`--disable-gpu`) | 202/202 |
| `plugins.length` | 5 | 202/202 |
| `hardwareConcurrency` / `deviceMemory` | 48 / 32 GB (host) · 48 / `null` | 190 · 12 |
| `languages` | `["en-US","en"]` default · `["pt-BR"]` Flank | 186 · 16 |
| `Intl` timezone | `UTC` default · `America/Sao_Paulo` Flank | 186 · 16 |
| `console.debug` getter (`Runtime.enable` tell) | `false` | 202/202 |

[E] Correlação bloqueio × tell: **nenhum tell discrimina** — `webdriver`, UA headless, screen
800×600 e WebGL indisponível aparecem em 100% das sessões, tanto nas 81 bloqueadas quanto nas
121 ok. `single_language` (só Flank) 16 sessões/5 bloqueadas, `timezone_utc` 186/76,
`ua_data_brands_empty` 28/17. Sem variação de egresso, o corpus **não atribui** bloqueio a tell.

## 5. Capacidade Raptors/host

Ondas `1,2,4` (7 Raptors medidos), PSS da árvore de processos [E]:

| Métrica | Valor |
|---|---|
| RSS/PSS por Raptor p50 | 236.205 KB (~231 MB) |
| RSS/PSS por Raptor p95 | 381.160 KB (~372 MB) |
| PSS total da onda 4 | 912 MB |
| Startup p50 / p95 | 158 ms / 181 ms |
| Tarefas (threads+procs) por Raptor | ~153 |
| Host: MemAvailable | 121.624 MB (48 CPUs, 322 GB totais) |
| Capacidade sob orçamento de 8 GB | **22 Raptors** |
| Capacidade a 25% da memória disponível (~30 GB) | **81 Raptors** |
| Capacidade pelo cgroup de pids (`max 1000`, compartilhado) | **6 Raptors** |
| Máximo concorrente medido com segurança | **4** |

[E] O limite prático neste container **não é memória**: é o cgroup `pids.max=1000` compartilhado
(~153 tarefas/Raptor ⇒ ~6 simultâneos, menos se outras lanes rodarem Chrome). Uma tentativa de
onda 8 estourou o cgroup (`fork: Resource temporarily unavailable` no crashpad do Chrome), por
isso o teto medido é 4 e o guard do teste para antes disso. Em host sem esse cap, a memória
permitiria ~22 Raptors num orçamento de 8 GB e ~81 a 25% do disponível.

## 6. Limitações

- **Confundidor de reputação/IP**: o corpus roda de um único egresso. Sem proxy de saída limpo e
  perfil novo, não se separa tell de reputação de IP [P]. Na pré-seleção de sites (fora do corpus)
  `curl` do mesmo host já recebia 403 de stackoverflow.com, zillow.com, datadome.co, akamai.com,
  paypal.com e ebay.com [E] — evidência de que parte dos bloqueios é do edge/IP, não do CDP.
- **1 versão/1 host**: Chrome for Testing 159.0.8154.59, Linux x86_64, root `--no-sandbox`,
  `--disable-gpu`; tells mudam com a versão e com a configuração de launch.
- **Sem headers de challenge legíveis**: `cf-mitigated` e afins são headers de resposta, não
  acessíveis por JS na página; a classificação usa status + marcadores visíveis/recursos.
- **Sem fingerprint de rede/TLS** (JA3/JA4, HTTP/2, WebRTC/DNS leak) nem de canvas/áudio/fontes;
  sem páginas logadas; sem interação humana simulada; captcha nunca resolvido.
- **Capacidade**: p95 com 7 amostras; PSS rateia memória compartilhada; o cgroup de pids é
  compartilhado com outras sessões do host; sem teste até o limite de memória (deliberadamente).
- **Flank**: subconjunto de 16 sessões, sem override de UA (evitar tell próprio); não é um teste
  estatístico de Flank.

## 7. Leitura do gatilho 2

| Termo | Medido | Atribuível a tells CDP/headless? |
|---|---|---|
| **>30% das sessões bloqueadas** | **40,1%** públicas [E] | **Não provado**: os mesmos tells estão em 100% das sessões, incluindo 121 ok; sem controle de egresso limpo não se separa tell de reputação [P] |
| **>100 Raptors/host inatingível no orçamento** | Não atingido: 4 medido, 6 pelo cgroup de pids, 22 (8 GB) / 81 (25% disponível) por memória [E] | Não demonstrado; o limite prático é o cgroup de pids, não memória |

[P] Leitura honesta: o termo de 30% foi **excedido numericamente**, mas o gatilho só se satisfaz
com atribuição a tells CDP/headless, que este corpus não estabelece. O termo de 100 Raptors/host
não foi atingido por memória, e o cap de pids do container impede medi-lo aqui. Nenhuma engine
própria se justifica por estes números sozinhos.

## 8. Próximo passo

1. Re-rodar o mesmo corpus com **egresso controlado** (proxy limpo + perfil novo vs atual) para
   separar reputação de tell; sem isso o gatilho 2-A fica indefinido.
2. Medir capacidade num host/sessão **sem o cgroup de pids de 1000** se o operador quiser o número
   de >100 Raptors/host; com o cap atual o teto é ~6.
3. P6-02 (CEF vs `//content`) segue como frente separada; não construir engine sem P6-03/P6-01
   formal e decisão do operador.

## 9. Evidência

- Teste: `rust/crates/browse-cdp/tests/detection_matrix.rs`
  (`detection_matrix_over_a_raptor_corpus`, `raptor_footprint_is_measured_on_this_host`).
- Logs: `/tmp/opencode/p6-01-tells-logs/{corpus-full.log,capacity.log}`; JSONL por sessão:
  `/tmp/opencode/p6-01-tells-logs/corpus.jsonl` (216 linhas, `BROWSE_TEST_CORPUS_JSONL`).
- Gates: `cargo fmt --all -- --check` (0); `cargo clippy -p browse-cdp --all-targets --locked -- -D warnings`
  (0); `cargo test -p browse-cdp --test detection_matrix --locked -- --test-threads=1` (2 passed,
  Chrome real). Orphans: 0 processos Chrome da lane ao fim; 8 perfis temporários de execuções
  falhadas foram removidos.
- Relacionados: [`P6-01-HEADLESS-TELLS.md`](P6-01-HEADLESS-TELLS.md) (baseline de tells),
  [`RUST-ENGINES.md`](RUST-ENGINES.md), [`CDP-LIMITS.md`](CDP-LIMITS.md), [`ROADMAP.md`](ROADMAP.md) §9.
