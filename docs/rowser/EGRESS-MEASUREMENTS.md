# Rowser — Egresso, proxy e leak pelo caminho da tool

> 2026-12-15. Worktree `/tmp/opencode/p1-egress`, branch `p1-egress` @ `a1f934c` (+ este doc e um
> teste novo, sem commit). Chrome for Testing `159.0.8154.59` headless, processo/próprio perfil por
> Raptor, fixtures loopback no próprio host. Sem relay vivo, sem browser do operador, sem rede
> pública.
>
> Marcação: **[E]** medido nesta lane · **[C]** lido no código/config · **[P]** recomendação,
> decisão ou pendência.
>
> Arquivo novo: `rust/crates/browse-relay/tests/egress_tool.rs` (3 testes, Chrome real). Nenhum
> código de produção foi alterado.
>
> **Atualização 2026-12-15 @ `eee9661` (supersede a decisão 407 abaixo):** 407 autenticado
> **via tool** (`flank.proxyRef` + `Fetch` no `RaptorDriver`, `a373bc7`/merge `cab3b7c`) —
> HTTP e HTTPS `CONNECT` medidos; ver §2/§3/§4. O retrato "407 autenticado via tool NÃO
> suportado" fica só como histórico da medição pré-`proxyRef` (`4287ddc`).

## 1. Metodologia

`browse-cdp/tests/flank_hardening.rs` prova as capacidades do Chrome por CDP browser-level cru
(407 via `Fetch.handleAuthRequests`, HTTPS `CONNECT`+407 com túnel TLS, SOCKS5, bypass, egress
distinto). Esta lane mede o que o **driver integrado** faz com o mesmo Flank:

- relay de teste com as Rowser tools registradas explicitamente (`start`/`ServeOptions` como
  `spawn_raptor.rs`), Chrome próprio via `OPENCODE_BROWSER_CHROME`;
- `spawn_raptor` com `flank.proxy`/`flank.proxyBypassList` reais → `launch_raptor` →
  `--proxy-server`/`--proxy-bypass-list` no processo do Raptor;
- proxy HTTP fixture em loopback (auth Basic opcional, relay/túnel opcional, bind de egress
  127.0.0.1/127.0.0.2, log de cada request line + veredito de auth);
- origem HTTP fixture (uma página) em loopback/IPv4 real do host; origem echo que devolve o peer IP;
- STUN mínimo (RFC 5389 binding + `XOR-MAPPED-ADDRESS`) em loopback para medir o source UDP do
  WebRTC;
- leitura da página pelas tools `eval`/`navigate` no tab do Raptor.

## 2. Resultados medidos

| Medição pelo caminho da tool | Resultado | Marca |
|---|---|---|
| Egress HTTP via `spawn_raptor` + proxy | Raptor A (proxy bound 127.0.0.1) → echo vê `peer=127.0.0.1`; Raptor B (proxy bound 127.0.0.2) → `peer=127.0.0.2`; IPs distintos | [E] |
| `proxyBypassList` honrado | entry com o IPv4 real do host → origem direta, proxy A com 0 requests para o host; o mesmo host sem entry → proxy B com ≥1 request | [E] |
| Bypass implícito de loopback | 127.0.0.1 **e** 127.0.0.2 são diretos sem entry (todo 127.0.0.0/8); por isso o teste de bypass explícito usa o IPv4 real do host, não loopback | [E] |
| DNS do host proxied | `origin.test` (sem resolução local) carrega pelo proxy e o log do proxy vê o **hostname**, não um IP pré-resolvido → DNS é feito no proxy | [E] |
| Proxy no caminho | proxy vê as requests do Raptor (hostnames reais), e tráfego de background/preconnect do Chrome (`update.googleapis.com`, `redirector.gvt1.com`) também apareceu no proxy | [E] |
| HTTP 407 sem `proxyRef` (regressão) | proxy responde `407 Proxy Authentication Required`; `spawn_raptor` falha: `net::ERR_INVALID_AUTH_CREDENTIALS`; a página nunca recebe o body do proxy | [E] |
| 407 autenticado via tool — HTTP | `flank.proxyRef` (`vault://…`, resolvido via secret resolver antes do launch, binding `https://proxy.invalid`, sem credencial inline) + pump `Fetch` (`Fetch.enable{handleAuthRequests:true}` pré-navigate, `Fetch.authRequired` `source=Proxy`→`Fetch.continueWithAuth{ProvideCredentials}`, `Fetch.requestPaused`→`Fetch.continueRequest`): corpo `proxied-ok` via proxy (só existe com auth; proxy viu challenge e retry com `Proxy-Authorization` esperado); forma JSON da credencial idem | [E] |
| 407 autenticado via tool — HTTPS CONNECT | idem com `proxyBypassList:"<-loopback>"`: proxy viu CONNECTs sem auth (407), retry com auth e **bytes de túnel** cliente→upstream > 0 (ClientHello TLS fluindo); página reporta `ERR_SSL_PROTOCOL_ERROR` (cert self-signed do stub, sem flag insegura no Raptor) — túnel provado no proxy, página TLS não carrega | [E] |
| Negativos `proxyRef` (via tool) | `proxyRef` sem `proxy`; ref não-`vault://`; `username`/`password` inline; userinfo+`proxyRef`; credencial malformada sem `:`; binding em origem errada; sem resolver → erro genérico, **zero launch**, canário ausente do erro/output | [E] |
| 407 autenticado por CDP (browser-level) | `flank_hardening` (5/5) prova HTTP 407→`continueWithAuth`→200 e HTTPS `CONNECT`+407→túnel TLS — capacidade do Chrome, regressão mantida | [C] |
| `flank.proxy` com userinfo | Chrome recusa: `net::ERR_NO_SUPPORTED_PROXIES`; nenhum `Proxy-Authorization` derivado de userinfo chegou ao proxy; output da tool sem user/senha; `flank.proxy` público = `"configured"` | [E] |
| HTTPS via proxy (tool) | com `proxyBypassList: "<-loopback>"` o proxy recebe `CONNECT 127.0.0.2:port`; a página não carrega (`net::ERR_SSL_PROTOCOL_ERROR`) porque o launch do Raptor não tem `--ignore-certificate-errors` e não há cert confiável de fixture | [E] |
| WebRTC host candidates | mDNS (`<uuid>.local`): o IP de interface não é exposto no host candidate | [E] |
| WebRTC srflx com STUN local | com o HTTP egress do Raptor em 127.0.0.2, o STUN local (UDP direto) devolve `srflx 127.0.0.1` → WebRTC **não** segue o proxy HTTP | [E] |
| WebRTC com STUN público / IP público real | não medido: sem rede pública autorizada nesta lane | [P] |
| DNS leak por interceptação | não medido: sem servidor DNS fixture; só foi medido o lado do proxy (quem resolve) | [C] |

Observações:

- O proxy do Flank é aplicado no processo inteiro do Raptor (`--proxy-server`), então todo o
  Chrome daquele Raptor (páginas, background, preconnect) usa o proxy — não existe proxy por aba
  nesse caminho.
- WebRTC/UDP é um canal separado do proxy HTTP: o candidato `srflx` revelou 127.0.0.1 mesmo com o
  egress HTTP em 127.0.0.2. Isso é o leak clássico de WebRTC, medido localmente.
- Os host candidates saem ofuscados por mDNS; sem mDNS (ou com `--disable-features`), o IP de
  interface apareceria.

## 3. Limitações honestas

- **[E] 407 autenticado pelo caminho da tool (HTTP + CONNECT):** `flank.proxyRef` é resolvido
  pelo secret resolver do relay (mesmo slot do `fill_secret`) **antes de qualquer launch**
  (`spawn_raptor`/`imprint_clone`/`hunt`), com binding obrigatório a `https://proxy.invalid`;
  valor (`username:password` ou JSON) vira `ProxyAuth` zeroizado no drop (`Debug` redigido:
  `ProxyAuth([redacted])`), nunca em argv/URL/log/serialização; `flank_public` segue só
  `"proxy":"configured"`, sem `proxyRef`/credencial. `RaptorDriver` arma `Fetch.enable` como
  1º comando da sessão (antes do navigate), pump dedicado responde só `source=Proxy`
  (`continueWithAuth`); `source!=Proxy` (401 de origem) → `Default` — credencial de proxy nunca
  vai ao servidor de origem. Sem `proxyRef`: nenhum pump/`Fetch.enable` (comportamento anterior).
- **[P] Limites do `proxyRef`:** o resolver real deve vincular o ref do proxy a
  `https://proxy.invalid` (só o fake de teste o faz hoje); resolver com capability-mint ligado
  **falha fechado** neste caminho (sem tab/`fh` para mintar); handler por sessão filha
  (`Target.attachedToTarget`→`Fetch.enable`) é best-effort — filha que navegue antes do enable
  assíncrono pode falhar o 407; sob lag extremo do broadcast um `authRequired` pode se perder
  (navegação falha tipada, sem vazamento/hang). SOCKS5 com auth e Digest/NTLM **não medidos**
  (fixture Basic). Userinfo no proxy segue recusado pelo Chrome (medido).
- **[E] HTTPS pelo proxy: túnel provado, página TLS não carrega:** o CONNECT autenticado flui
  (bytes de túnel > 0 no proxy), mas a página não valida sem certificado confiável; o Raptor
  não recebe `--ignore-certificate-errors` (não adicionar flag insegura por teste).
- **[P] Egress público não medido:** os IPs distintos são loopback bind (127.0.0.1/127.0.0.2), não
  IP público de saída. Um endpoint público de echo exigiria rede pública autorizada e não traria
  ganho sobre a prova de bind do proxy.
- **[C] DNS leak parcialmente medido:** foi provado que hosts proxied têm DNS resolvido pelo proxy
  (hostname chega no proxy). Não há fixture de resolver DNS para provar ausência de consultas
  locais em todos os caminhos (ex.: preconnect, WebRTC, host bypassed).

## 4. Decisão sobre o critério §12 (Fase 1)

Critério 1 do `ROADMAP.md` §12 pede: egress IP distinto + 407 autenticado (HTTP e HTTPS CONNECT) +
bypass honrado, com zero segredo em log.

- **Egress distinto pelo caminho da tool: medido [E].**
- **Bypass honrado: medido [E]** (incluindo a pegadinha do bypass implícito de loopback).
- **407 autenticado pelo caminho da tool: FECHADO para HTTP e HTTPS CONNECT/túnel [E]**
  (`a373bc7`, merge `cab3b7c`/`eee9661`): `flank.proxyRef` via secret resolver (binding
  `https://proxy.invalid`) + `Fetch` pump no `RaptorDriver`; HTTP `proxied-ok`, CONNECT com
  retry autenticado e bytes de túnel > 0; negativos zero-launch com canário ausente. Limites:
  página TLS não carrega (cert self-signed, sem flag insegura), capability-mint falha fechado,
  SOCKS5/Digest/NTLM não medidos, sessão filha best-effort.
- **WebRTC leak: medido [E]** (UDP direto, mDNS nos host candidates); DNS leak parcial [C]; IP
  público [P].

**[P] Recomendação (atualizada):** o 407 via tool está medido como escrito; o que resta é
aceite do operador das evidências locais (e egress público/STUN público/DNS intercept formal,
ainda não medidos) ou medição externa futura autorizada. Egress/bypass/WebRTC já têm medição
suficiente para aceite.

## 4.1 Aceite formal / ressalvas (2026-12-15)

Lane `p1-caveats` @ `b7080cd`, worktree `/tmp/opencode/p1-caveats`; medições locais (loopback,
Chrome headless próprio, sem rede pública, sem relay vivo `:19988`). Marcação como em §1.
Nenhum código de produção foi alterado.

| Item | Estado medido | Decisão |
|---|---|---|
| Página HTTPS pelo CONNECT autenticado | **[E] carrega agora**, com pin estreito: cert gerado na lane (`openssl req -x509`, SAN `IP:127.0.0.2`) + wrapper executável em `OPENCODE_BROWSER_CHROME` que só acrescenta `--ignore-certificate-errors-spki-list=<sha256 do SPKI>`; proxy Basic 407 + `flank.proxyRef`; corpo `cert-ok` lido da página via `eval` (`egress_tool.rs`, módulo `tls_pin`, `#[cfg(unix)]`). Honesto: **não** é certificado publicamente confiável; é pin de teste para uma folha, **não** o flag amplo `--ignore-certificate-errors`; wrapper só existe no scratch do teste, produção intacta | Aceito como evidência de fixture [P]: túnel **e página** provados; produção segue sem flag insegura |
| DNS leak formal | **[P] limitação:** provar ausência de consulta DNS local exigiria mudar `/etc/resolv.conf`, iptables ou netns do host/container — proibido nesta lane. Evidência atual **[E]**: `origin.test` não resolve localmente e carrega pelo proxy, e o log do proxy vê o **hostname** (DNS resolvido no proxy) | Aceite do operador sobre a evidência local, ou medição externa autorizada futura |
| Egress público / STUN público | **[P] não medido** (sem rede pública autorizada). Evidência **[E]** é local: binds 127.0.0.1/127.0.0.2 no proxy e STUN em loopback | Aceite do operador; não bloqueia §12 (critério pede egress distinto medido, feito localmente) |
| capability-mint no `proxyRef` | **[P] contrato mantido: falha fechado.** `proxyRef` resolve por `resolve_in_context(ref, Some("https://proxy.invalid"))`; não há tab/field honesto para mintar. Teste novo `egress_caveats.rs`: resolver com capability-mint sem contexto (o real `HttpSecretResolver`) e resolver canário que recusa → erro genérico, **zero driver/tab**, nenhum request ao resolver/mint, canário/capability ausentes do erro. O `vault://` ref aparece no erro porque o relay o cita por design (localizador, não segredo) | Aceito: fail-closed é o contrato deste caminho; abrir lane de resolver real/bind só com decisão do operador |
| 100 browser-contexts vs processo-por-Raptor | **[P] aceito como atendimento §12 Fase 1, com processo-por-Raptor mantido:** o medido (`browser_context_lifecycle`, `ace2d10`, 100 create/dispose 512 ms, baselines flat) é browser-level **dentro** do Raptor ≠ pool; relay/extensão segue sem `createBrowserContext` ([`CDP-LIMITS.md`](CDP-LIMITS.md)), e o isolamento do produto é processo Chromium por Raptor | Aceito; sem exigir pool |
| SOCKS5 / Digest / NTLM auth | **[P] ressalva aceita:** §12 pede 407 autenticado em HTTP e HTTPS `CONNECT`; Basic está medido ([E], §2). SOCKS5/Digest/NTLM não são requeridos pelo critério e **não medidos** | Aceito como fora do critério; medir só se o operador pedir |

Comandos desta lane (mesmo ambiente de §5; `egress_caveats` não usa Chrome):

| Comando | Resultado |
|---|---|
| `cargo test -p browse-relay --test egress_tool --locked -- --test-threads=1` | **5 passed**, 0 failed (4 anteriores + `tls_pin::spawn_raptor_https_page_loads_through_the_authenticated_connect_with_a_pinned_cert`) |
| `cargo test -p browse-relay --test egress_caveats --locked -- --test-threads=1` | **1 passed**, 0 failed |
| `cargo test -p browse-cdp --test flank_hardening --locked -- --test-threads=1` | **5 passed**, 0 failed (regressão) |
| `cargo clippy -p browse-relay -p browse-cdp --all-targets --locked -- -D warnings` | exit 0 |
| `cargo fmt --all -- --check` | exit 0 |

## 5. Comandos e resultados

Ambiente: `PATH=/root/.cargo/bin:$PATH CARGO_TARGET_DIR=/tmp/opencode/target-p1-egress
CARGO_BUILD_JOBS=2 OPENCODE_BROWSER_CHROME=/tmp/opencode/chrome/chrome-linux64/chrome`
(e `BROWSE_TEST_CHROME` igual para o teste do `browse-cdp`).

| Comando | Resultado |
|---|---|
| `cargo test -p browse-relay --test egress_tool --locked -- --test-threads=1` | **3 passed**, 0 failed (~2,3 s) na lane original; **4 passed** após `proxyRef` (`spawn_raptor_with_proxy_ref_answers_http_407_and_refuses_bad_refs_before_spawn`: HTTP+CONNECT+negativos) |
| `cargo test -p browse-cdp --test flank_hardening --locked -- --test-threads=1` | **5 passed**, 0 failed (regressão) |
| `cargo clippy -p browse-relay -p browse-cdp --all-targets --locked -- -D warnings` | exit 0 |
| `cargo fmt --all -- --check` | exit 0 |

Nenhum processo Raptor ou perfil temporário ficou para trás depois dos testes (`pgrep
rowse-raptor-<pid>` vazio; o cenário destrói os Raptors mesmo em falha).
