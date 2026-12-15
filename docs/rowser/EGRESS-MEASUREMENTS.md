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
| HTTP 407 sem handle de auth | proxy responde `407 Proxy Authentication Required`; `spawn_raptor` falha: `net::ERR_INVALID_AUTH_CREDENTIALS`; a página nunca recebe o body do proxy | [E] |
| 407 autenticado por CDP | `flank_hardening` (5/5) prova HTTP 407→`continueWithAuth`→200 e HTTPS `CONNECT`+407→túnel TLS; **não** é o caminho da tool | [C] |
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

- **[C] Sem 407 autenticado pelo caminho da tool:** `RaptorDriver` só passa `--proxy-server` e
  `--proxy-bypass-list`; não arma `Fetch.enable { handleAuthRequests }` nem
  `Fetch.continueWithAuth`, e o relay não expõe `protocol_send` ao agente. Userinfo no proxy não é
  suportado pelo Chrome (medido). O driver não tem `proxyRef`/PAC.
- **[E] HTTPS pelo proxy sem página carregada:** o CONNECT é real, mas o túnel TLS não pode ser
  validado sem um certificado confiável; o Raptor não recebe `--ignore-certificate-errors`.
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
- **407 autenticado pelo caminho da tool: NÃO medido [C]**; só existe no nível CDP
  (`flank_hardening`). Fechar exige implementar auth de proxy no `RaptorDriver` (Fetch
  `handleAuthRequests`/`continueWithAuth`) ou `proxyRef`, com a credencial vinda de resolver/vault e
  nunca da URL.
- **WebRTC leak: medido [E]** (UDP direto, mDNS nos host candidates); DNS leak parcial [C]; IP
  público [P].

**[P] Recomendação:** o operador só deve declarar a Fase 1 fechada se aceitar a evidência CDP-level
do 407 + o gap do driver documentado; para fechar o critério como escrito, a pendência é auth de
proxy no caminho da tool (P1-03/P5-08 `proxyRef`). Egress/bypass/WebRTC já têm medição suficiente
para aceite.

## 5. Comandos e resultados

Ambiente: `PATH=/root/.cargo/bin:$PATH CARGO_TARGET_DIR=/tmp/opencode/target-p1-egress
CARGO_BUILD_JOBS=2 OPENCODE_BROWSER_CHROME=/tmp/opencode/chrome/chrome-linux64/chrome`
(e `BROWSE_TEST_CHROME` igual para o teste do `browse-cdp`).

| Comando | Resultado |
|---|---|
| `cargo test -p browse-relay --test egress_tool --locked -- --test-threads=1` | **3 passed**, 0 failed (~2,3 s) |
| `cargo test -p browse-cdp --test flank_hardening --locked -- --test-threads=1` | **5 passed**, 0 failed (regressão) |
| `cargo clippy -p browse-relay -p browse-cdp --all-targets --locked -- -D warnings` | exit 0 |
| `cargo fmt --all -- --check` | exit 0 |

Nenhum processo Raptor ou perfil temporário ficou para trás depois dos testes (`pgrep
rowse-raptor-<pid>` vazio; o cenário destrói os Raptors mesmo em falha).
