# Rowser — Arquitetura de Ponte & Intervenção Humana Mínima (research, 2026-12-15)

> **Status:** refinamento paralelo da research note do operador
> "Arquitetura de Ponte & Intervenção Humana Mínima em Browser" contra o repo real.
> Documento de pesquisa/spec — **não** implementa nada, **não** adota lib nova e
> **não** abre o gate da Fase 6. Não edita os docs existentes; linka-os:
> [`RESEARCH-INTERVENTION-BRIDGE.md`](RESEARCH-INTERVENTION-BRIDGE.md) (wireframe/conceito visual),
> [`PRODUCT-VISUAL.md`](PRODUCT-VISUAL.md) (superfície de operação),
> [`HUMAN-CONTROL.md`](HUMAN-CONTROL.md) (contrato de takeover/lease),
> [`SECURITY.md`](SECURITY.md) (guardrails), [`CDP-LIMITS.md`](CDP-LIMITS.md) (limites `chrome.debugger`/relay),
> [`INTEGRATION.md`](INTEGRATION.md) (tools/fluxos reais atrás da flag).
> Marcadores: **[E]** medido/lido nesta lane · **[C]** código/doc local ·
> **[P]** proposta/julgamento (não é fato nem medição).
> Sem PII, sem segredo, sem handle real — só placeholders.
>
> **Atualização pós-`p4-relay`/`p4-core` (2026-12-15, @ `8304a9c`/`00ddb3e`):** o gate
> `protocol_send` no dispatch do relay e o B10 no stream **foram fechados no relay**
> ([`FLARE-AUDIT-TUNNEL.md`](FLARE-AUDIT-TUNNEL.md) §8; [`SECURITY.md`](SECURITY.md) §8.4); a
> `p4-core` (`00ddb3e`, §8.8) fechou também o gate no driver (`GuardedTabDriver::protocol_send`/
> `check_paused`) e no `check_lease` do `execute` aninhado, renovou a capability expirada em
> `Paused` (`view:"renewed"`/`token_renewed`, supersede OOB, deadline da pausa intocado) e
> reconciliou as trilhas de audit. O corpo abaixo preserva o estado em que a pesquisa foi
> escrita; onde ele diz "B10 não wired"/"gate cru pendente", ler **fechado** (dispatch +
> driver/seam), com as ressalvas restantes: `execute` real não é linkado nos testes do relay
> (seam `check_lease` provado), `foreground`/`bringToFront` não passam por `check_lease`,
> chave/replay HMAC em memória, sink de audit externo inexistente/journal single-host e
> WebRTC/QUIC só ADR-2 continuam abertos.

## 1. Decisão preservada (research note do operador)

Três afirmações estruturam tudo abaixo; esta nota as preserva e só as verifica/refina:

1. **Papel da ponte = fila de exceções humanas, não remote desktop.**
   Controle automatizado enxuto; o painel existe só para bloqueios humanos
   (desafios/sliders CAPTCHA, aprovações sensíveis de segredos/TOTP).
   **Não** virar stream contínuo de todas as abas nem console de supervisão permanente.
2. **Handoff para o browser principal via extensão, sob demanda.**
   Quando o operador quiser ver/navegar com conforto humano, a visualização/controle
   vai para o browser convencional do usuário com a extensão (`v0.4.0` na nota do operador;
   identidade real no repo: §2.1).
3. **Aviso contra supervisão humana em grandes automações.**
   Transmissão/supervisão completa **não é recomendada para automações massivas**:
   gargalo de I/O/stream, contaminação de estado e perda de isolamento.
   Automação em escala roda em background/headless; humano entra pontual.

Referências citadas pela nota do operador (avaliadas na §3–§4, **nenhuma adotada**):
`@opencode/browse` (MCP + extensão Chromium, grupos/segundo plano, empréstimo de aba,
handoff em login/2FA); pontes CDP/BiDi em Rust `chromium-bridge`, `cdp-browser-lite`,
`rustenium`; ponte extensão↔binário nativo Rust via Chrome Native Messaging
(stdio, 4 bytes de comprimento + JSON; `chrome_native_messaging` / exemplo
`ajnewlands/chrome-ext`) e `firefox_webdriver` (cliente-servidor Rust + WebExtension
orientada a eventos via WebSocket, sem polling).
Critérios da nota: fronteira de responsabilidade; semântica de handoff
antes/durante/depois; observabilidade da fila (origem + tempo de espera:
bloqueio pontual × falha sistêmica). Cada critério vira spec/checklist nas §5–§8.

## 2. Verificação contra o repo real

### 2.1 Versões e identidade da extensão [C]/[E]

| Peça | Valor medido nesta lane | Fonte |
|---|---|---|
| Workspace Rust | `0.4.0` | `rust/Cargo.toml:21` (`[workspace.package] version`) |
| Pacote npm/TS raiz | nome `rowser`, `0.4.0` | `package.json:3-4` |
| Extensão (manifest) | nome **`OpenCode Browse`**, `version: 0.4.0`, MV3, `minimum_chrome_version: 125` | `public/manifest.json:2-6` |
| Base upstream declarada | fork `ephemeral-browse` com upstream `anomalyco/browse` **v0.4.0** mergeado | `docs/rowser/ARCHITECTURE.md:3` |
| Protocolo da extensão | **v3** (`EXTENSION_PROTOCOL_VERSION = 3`, mínimo = máximo) | `rust/crates/browse-relay/src/protocol.rs:17-18` |
| Superfície default | 35 tools MCP, flag Rowser OFF intacta | `HUMAN-CONTROL.md:6-8`, `INTEGRATION.md:58` |

**Correções honestas à nota do operador:**

- O número `0.4.0` confere nos três lugares **[E]**, mas a extensão no repo
  **ainda se chama "OpenCode Browse"** — não houve rename para "extensão Rowser"
  (mesma correção C1 de [`RESEARCH-INTERVENTION-BRIDGE.md`](RESEARCH-INTERVENTION-BRIDGE.md) §3).
- **Não** afirmo paridade byte-a-byte com o pacote publicado `@opencode/browse`:
  esta lane não consultou o registry upstream; o verificável localmente é
  manifest `0.4.0` + base declarada v0.4.0 mergeada **[C]**. "Versões iguais"
  ≠ "binários idênticos ao upstream" — fork tem `browse-*`/`rowser-*` próprios.
- Protocolo v3 ≠ versão `0.4.0`: são eixos distintos (wire vs release).

### 2.2 O que existe hoje (primitivas reais) [C]

| Primitiva | Onde | Papel na ponte |
|---|---|---|
| `browse-cdp` (driver próprio, browser-level) | `rust/crates/browse-cdp/` | Launch/processo-por-Raptor (`launch_raptor`, `browser.rs:175`), CDP profundo; **não** é `chromium-bridge`/`cdp-browser-lite` |
| `browse-bidi` | `rust/crates/browse-bidi/` | WebDriver BiDi existente (conformidade), não `rustenium` |
| Extensão protocolo v3 + relay HTTP/WS loopback | `src/background/agent-relay/*`, `browse-relay/src/protocol.rs` | Abas do browser do operador, grupos (`tabs`/`tabGroups`), empréstimo (`lent`), pairing v3 (`PAIRING_SCHEME`, ECDH+HMAC em `pairing.rs`) |
| `handoff` (extensão) | `browse-relay/src/tools.rs:600` | Pausa por aba emprestada com mensagem ao usuário (login/2FA no browser principal) |
| `request_flare` | relay, via `handoff` atual | Pausa CAPTCHA/Flare com token interno (`INTEGRATION.md:321`) |
| `human_control` | `browse-relay/src/human_control.rs`, atrás da flag | Takeover nativo **só em aba Raptor**: `request/take_over/release/status`; token OOB (§6) |
| `rowser-stream` (`HumanControl`, `GatedTab`) | `rust/crates/rowser-stream/src/{state,gate,server}.rs` | Lease single-use, WS/JPEG loopback, crop, audit metadata-only |
| `rowser-vault` + `vault_fill`/`vault_totp` | `rust/crates/rowser-vault/`, `browse-page` | Preenchimento cego `vault://…`, TOTP RFC 6238 single-use, `SecretValue` zeroizado |
| `spawn_raptor`/`hunt`/`destroy_raptor` | relay + `browse-cdp` | Execução autônoma headless por processo (§5a) |
| Crates no workspace | 15 diretórios em `rust/crates/*` (14 `browse-*`/`rowser-*` + `browse`) | `members = ["crates/*"]`, `rust/Cargo.toml:3` |

### 2.3 O que **não** existe hoje [E]/[C]

| Alegação da nota/conceito | Realidade |refs |
|---|---|---|
| Native Messaging extensão↔Rust | **Não usado.** Manifest sem permissão `nativeMessaging`; nenhum `connectNative`/`nativeMessaging` em `src/`/`rust/crates/` (grep vazio, §Referências/Método) | `public/manifest.json:29-42` |
| Crates `chromium-bridge`, `cdp-browser-lite`, `rustenium`, `firefox_webdriver`, `chrome_native_messaging` | **Ausentes** do workspace e do `Cargo.lock` (grep por nome = vazio); não avaliadas em [`RUST-ENGINES.md`](RUST-ENGINES.md) (que cobre `chromiumoxide`/`chromey`/`thirtyfour`/`fantoccini` como clientes de protocolo) | `rust/Cargo.toml`, `rust/Cargo.lock` |
| Redirect "transmissão completa de todas as abas → browser principal" | **Gap C3** (decisão do operador): hoje é takeover por Raptor/aba (`rowser-stream`) ou aba emprestada via extensão — não há "todas as abas" num clique | `RESEARCH-INTERVENTION-BRIDGE.md` §3-C3, §9 |
| Fila UI persistente da ponte | Não existe UI; lease/audit em memória, token OOB via gancho/webhook (§6, §7) | `HUMAN-CONTROL.md` §13 |
| `Target.createBrowserContext` no relay/extensão | Recusado pelo Chrome (`-32000 Not allowed`); isolamento = processo-por-Raptor | [`CDP-LIMITS.md`](CDP-LIMITS.md) §2–§4 |

## 3. Crivo das pontes citadas (engines/protocolos) [P]

Crivo herdado de [`RUST-ENGINES.md`](RUST-ENGINES.md) §4 e
[`RESEARCH-SYNTHESIS.md`](RESEARCH-SYNTHESIS.md): **paridade** (CDP/BiDi/AX/input no
Chromium pinado), **licença**, **custo** (build/CI/manutenção/supply), **sem trocar
engine sem gatilho**, **gate P6-03 intocado** (`//content` só com 3 gatilhos +
1,5–2 FTE C++ + decisão do operador; `ROADMAP.md:25,243`). Sem bench local, nenhuma
promoção — mesma regra de "sem lib nova sem gatilho/ADR".

| Candidata citada | O que é [nota do operador] | Verificação local [E] | Julgamento pelo crivo [P] |
|---|---|---|---|
| `chromium-bridge` | CLI Rust sobre CDP (abas/navegar/eval/AXTree/snapshots/rede) | Fora do workspace/lock; sem menção em `RUST-ENGINES.md` | Sobreposição direta com `browse-cdp` próprio (browser-level, AX/`backendNodeId`, screencast). Trocar = reescrita sem ganho de engine; licença/manutenção **não verificadas** nesta lane. **Watchlist, não dependência** |
| `cdp-browser-lite` | Ciclo de vida de instâncias Chromium/Chrome + multiplexação de abas sobre CDP | Fora do workspace/lock | Multiplexar abas num processo conflita com a decisão provada processo-por-Raptor (isolamento de perfil/proxy/egresso, `CDP-LIMITS.md` §4). Só faria sentido atrás de spike com paridade medida — **não perseguir** |
| `rustenium` | Abstração Rust WebDriver BiDi + CDP (Chrome/Firefox) | Fora do workspace/lock; `browse-bidi`/`browse-conformance` já existem | Útil só como referência de conformidade BiDi; substituir driver provado por abstração nova viola "não trocar sem gatilho". **Referência** |
| `firefox_webdriver` | Rust + WebExtension via WebSocket orientada a eventos, sem polling | Fora do workspace/lock; relay já tem `browse-relay/src/firefox.rs` + testes próprios | Event-driven sem polling é alinhado ao desenho (extensão observa via eventos), mas o cliente citado não é o driver atual e Firefox não é alvo de produção das fases 0–5. **Referência de desenho** |
| `chrome_native_messaging` (+ `ajnewlands/chrome-ext`) | Serviço Rust via stdio (length-prefix + JSON), fila/barramento multi-sessão | Fora do lock; manifest sem `nativeMessaging` | Ver §4: custo de instalação por SO/manifesto/updates sem ganho provado sobre relay+pairing. **Não adotar sem gatilho/ADR** |

Nenhuma das cinco muda o veredito de `RUST-ENGINES.md` §1.1 ("não trocar a engine
de produção agora"): clientes de protocolo não reduzem tell CDP nem RSS, e
control-plane/vault/lease continuam sendo código nosso de qualquer forma **[P]**.

## 4. Native Messaging vs relay HTTP/WS local atual [P]

| Dimensão | Native Messaging (proposto) | Relay atual [C] |
|---|---|---|
| Transporte | stdio do host nativo: inteiro 32-bit (ordem nativa) de comprimento + JSON por mensagem; 1 host por extensão | HTTP/WS loopback + pairing v3 (código curto single-use → ECDH → token por perfil, HMAC por nonce; `pairing.rs:19,97-131`) |
| Instalação | **Manifesto do host por SO**: arquivo JSON + (no Windows) chave de registro; caminhos variam por SO/usuário | Relay já instalado/executado pelo CLI; extensão carrega pairing file — sem registro de SO |
| Updates | Binário nativo + manifesto precisam ser atualizados/reinstalados em cada máquina; downgrade/rollback é do instalador | Atualizar relay/extensão não toca registro do SO |
| Autenticação | `allowed_origins` no manifesto amarra a extensão, mas **não** substitui auth de sessão: qualquer processo local com o manifesto… na prática qualquer extensão listada fala com o host; pairing/HMAC teria de ser reinventado dentro do protocolo nativo | Pairing/HMAC já existe e é provado; token `:19988`-style fora do escopo desta nota |
| Multi-sessão/fila | Host stdio é 1 pipe por conexão da extensão: fila/barramento multi-sessão é **desenho nosso** a construir e provar (a crate citada é framing, não a fila) | Relay já multiplexa sessões/abas/Raptors com lease/audit |
| Superfície de ataque | Novo binário escutando como host privilegiado do ponto de vista da extensão; erro de framing = host morto; debug/logs fora do relay | Superfície loopback já auditada (guardrails, read-only, B10 em `SECURITY.md`) |
| Firefox | Manifesto e semântica diferentes (precisa do host escrito à parte) | `firefox.rs` já trata o caminho Firefox no relay |

**Recomendação [P]: não adotar Native Messaging sem gatilho + ADR.**
Gatilho aceitável = limitação medida do relay (ex.: latência/feedback que loopback
não sustente, ou requisito de distribuição que proíba porta local) **com bench**
contra o relay atual no mesmo harness. Até lá, o framing de 4 bytes + JSON é
detalhe de transporte — e a decisão de produto (§1.1) é justamente que o
transporte é detalhe interno, nunca a superfície. Adotar a crate sem o gatilho
trocaria pairing provado por instalação por SO não provada.

## 5. Fronteira de responsabilidade (contrato)

| | (a) Execução autônoma / headless | (b) Fila de exceções humanas | (c) Inspeção humana completa (browser principal) |
|---|---|---|---|
| **Quem roda onde** | Raptor headless, 1 processo Chromium por Raptor (`spawn_raptor`/`launch_raptor`, perfil `--user-data-dir` temporário único com 0700) | Mesma aba Raptor pausada por lease; segredos por `vault_fill`/`vault_totp` cegos | Browser do operador via extensão protocolo v3 (abas emprestadas/`lent`, grupos) |
| **Superfície** | Tools do agente (`ax_snapshot`, `act`, navegação, `hunt`) | `request_flare`, `human_control`, aprovações `vault_totp`/`vault_fill` (só metadados/ref), token OOB, B10 | `handoff` por aba emprestada + painel/extensão; **sem** promessa de "todas as abas" (gap C3) |
| **Isolamento** | Processo + perfil + proxy/egresso por Raptor; irmãos não pausam | Lease por `(raptor_id, tab_id, origin)`; 1 lease não-terminal por chave (`busy`) | Perfil do operador; **nada** do Raptor migra para cá (§6) |
| **Segredo na tela** | Nunca (valor só em `SecretValue` zeroizado) | Nunca: aprova = autorizar fill cego single-use; código/seed/token jamais renderizados | Nunca: campo revelado ⇒ B10 bloqueia captura (§6) |
| **Escala** | É o caminho de escala (background) | Pontual por desenho (1 ativo por vez na UI-conceito) | Supervisão pontual; **não recomendada para grandes automações** (§1.3) |
| **Estado de implementação** | Existe (fases 0–5) | Existe no motor; UI/fila-visual é conceito (`RESEARCH-INTERVENTION-BRIDGE.md`) | Extensão/empréstimo existe; redirect "transmissão completa" é **gap C3** |

Regra de fronteira [P]: (b) nunca vira (a) disfarçado (humano não dispara automação
nova pela ponte) e (c) nunca é pré-requisito de (a)/(b) — largar (c) não pode
derrubar Raptor nenhum.

## 6. Semântica de handoff — spec antes/durante/depois

### 6.1 Máquina de estados (lease do Raptor) [C]

```text
running → challenge_detected → handoff_requested → paused
        → human_active → verifying → resumed | failed | expired
```

Fonte: [`HUMAN-CONTROL.md`](HUMAN-CONTROL.md) §2 (`rowser-stream/src/state.rs`).
`agent_paused=true` de `handoff_requested` até `verifying`. Transições:
`begin_challenge` cria em `challenge_detected` (`busy` se já há lease não-terminal
na mesma `(raptor_id, tab_id, origin)`); `take_over` emite `handoff_requested`+`paused`;
`authenticate`/`resume` → `human_active` com ticket rotativo; `release` →
`verifying`+`resumed` e revoga credenciais; timer de expiração autoritativo (P1).

### 6.2 Antes / durante / depois [C]+[P]

| Dimensão | Antes (agente dirige) | Durante (humano assume) | Depois (devolve) |
|---|---|---|---|
| **Posse da aba** | Agente via `TabDriver`; irmãos livres | `GatedTab` recusa escrita do agente (`Refused("paused_for_human")`); humano injeta no **mesmo driver** (`Input.dispatch*`), não via `GatedTab` | `release` revoga o challenge; `GatedTab` volta a aceitar; refs/antigas **não** devem ser reutilizadas (: `act` revalida snapshot) |
| **Limite honesto do gate** | — | `GatedTab` cobre a superfície semântica `TabDriver`; o caminho cru `protocol_send` no dispatch do relay **ainda não é fechado pelo lease** (H7-09 parcial, `SECURITY.md` §8) — pausa ≠ sandbox total | Fechar o caminho cru é pré-requisito p/ prometer "agente congelado" (§8) |
| **Credencial** | Nenhuma em trânsito | Token `rstr1.<payload>.<mac>` HMAC single-use, bind `(kind, raptor, tab, origin, challenge, exp, jti)`; TTL auth default 60 s (clamp 1..300), resume 120 s | `release/revoke/fail/expire` revoga na hora; `jti` gasto só em verify bom; >5 falhas/10 s → `rate_limited` |
| **Entrega do token** | — | **Out-of-band** (`take_pending_token`/webhook): nunca em output/audit/erro/DOM da ponte | Sem painel integrado hoje — gap conhecido, não contornar expondo o token na tool |
| **Cookies/perfil** | Perfil temporário do Raptor (`--user-data-dir` único) | **Nada muda de perfil**: o humano dirige os pixels da mesma aba/processo. Cookies/storage são do perfil do Raptor, não do browser principal | Nada é exportado automaticamente para o perfil do operador |
| **Browser principal (extensão)** | Abas próprias do operador; extensão só empresta aba nomeada (`lent`) quando o agente abre/usa | `handoff` (extensão) mostra mensagem na aba emprestada; aba Raptor e aba emprestada são mundos separados | Aba emprestada volta ao operador (lent ≠ fechada); aba Raptor segue no processo do Raptor |
| **Desconexão** | — | Graça default 5 s (clamp 10 ms..1 h): resume dentro dela segue `human_active` com ticket novo; sem resume → `failed/human_disconnected` + revogação | 2ª `auth` com controlador ativo → `busy` sem gastar token; `resume` substitui explicitamente (`substituted`) |
| **Expiração/cancelamento** | Pausa default 600 s (clamp 1..3600; `request_flare` idem) | Timer servidor expira → terminal `expired`; expirou = **novo pedido**, nunca "reativar" token | Outcomes terminais: `resumed`, `timeout`, `cancelled`, `failed/*`, `expired/*` conforme `HUMAN-CONTROL.md` §10 |
| **Segredo/B10** | `vault_fill`/`vault_totp` cegos single-use (TOTP janela 30 s) | Senha `type=password` mascarada pelo browser; **B10**: campo revelado ⇒ zero snapshot/screenshot/recording/HAR/eval da aba. B10 é gate do relay e **não** está wired no stream do crate — integração deve consultar B10 antes de frame/gravar; pixel não é redigido | Segredo nunca aparece em audit/erro/log em nenhum dos três tempos |
| **Auditoria** | `start` | `take_over`, `auth`, `resume_auth`, `auth_failed` | `release`, `revoke`, `fail`, `expire` — só metadados (§7) |

### 6.3 Explicitamente **não suportado** hoje [C]

- Mover aba Raptor (processo/perfil/cookies/sessão) para o browser principal,
  ou vice-versa. Não há migração de cookies, storage, IndexedDB ou sessão entre
  os dois mundos — a "separação de perfis" é justamente o anti-contaminação (§1.3).
- "Transmissão completa de todas as abas" num botão (gap C3): existe takeover
  por Raptor/aba (WS/JPEG loopback, sem TLS) e empréstimo por aba via extensão.
- Screencast de aba em background pela extensão (0 frames sem aba visível,
  `CDP-LIMITS.md` §2) — supervisão contínua de abas ocultas não é via viável
  pela extensão; reforça o aviso de escala.
- Fila persistente entre restarts: lease/token/audit em memória (restart perde
  replay cache e leases; `HUMAN-CONTROL.md` §13).

## 7. Observabilidade da fila (metadata-only)

### 7.1 Modelo proposto [P] × campos reais [C]

Modelo-alvo por item da fila: `process` (raptor/hunt), `contexto/sessão`,
`raptor_id`, `tab_id`, `origin`, `challenge_kind`, `enqueued_at`, `expires_at`,
`wait_ms`, `state`, `outcome` — **sem** token, texto, seed ou valor.

| Campo do modelo [P] | Estado real [C] | Onde |
|---|---|---|
| `raptor_id` / `tab_id` / `origin` / `challenge_kind` | ✅ `LeaseView`/`StatusEvent`/`AuditRecord` | `rowser-stream/src/state.rs:100-154` |
| `state` / `outcome` | ✅ enum de lease + outcome estático; eventos `start\|take_over\|auth\|resume_auth\|release\|revoke\|fail\|expire\|auth_failed` | `AuditRecord.event/outcome` |
| `enqueued_at` | ✅ `created_unix` (segundos) no lease; `at_unix_ms` (ms) no flare | `LeaseView.created_unix`, `FlareEvent.at_unix_ms` |
| `expires_at` | ✅ `expires_unix` (segundos) | `LeaseView.expires_unix` |
| `session_id` / `hunt_id` | ⚠️ Parcial: `hunt_id` no flare e no vault; **ausente** do `AuditRecord` do stream (= `(raptor,tab,origin,challenge)` é a chave) | `rowser-flare/src/audit.rs:64-69`, `rowser-vault/src/audit.rs:168-177` |
| ids do vault (P5-10) | ✅ `VaultAuditRecord`: evento fechado, `raptor/session/hunt/imprint`, `tab_hash`/`jti_hash` truncados, `reason` fechado — **sem timestamp** e sem campo livre (por desenho) | `rowser-vault/src/audit.rs:1-13,168-177` |
| `wait_ms` (espera na fila) | ❌ **Gap.** O `wait_ms()` existente é outra coisa: timeout (env, default 15 s) de espera por o desafio limpar (`browse-page/src/challenge.rs:253-256`) — **não reutilizar o nome** para espera de fila sem distinguir | — |
| aging / profundidade da fila | ❌ **Gap.** Não há contador de pendentes nem idade-do-mais-antigo exposto; `human_control status` devolve leases/audit, não agregados de fila | `browse-relay/src/human_control.rs:342-359` |
| alerta "bloqueio sistêmico" | ❌ **Gap.** Sem limiar, sem agregação por origem/`challenge_kind`, sem taxa de expiração | — |
| telemetria de stream | ✅ `StreamMetrics {frames_sent, dropped_frames, coalesced_frames, status_dropped}` (agregado do servidor, não por lease) | `rowser-stream/src/server.rs:222-231` |
| `EventLog` (flare) | ✅ `FlareEvent` fechado: `raptor_id`, `hunt_id?`, `origin?`, `ttl_seconds?`, kind→outcome, `at_unix_ms` | `rowser-flare/src/audit.rs:62-135` |

**Leitura:** a matéria-prima metadata-only já existe e é fechada por desenho
(sem campo para valor — não dá para vazar por acidente via API). O que falta é
**derivação**: `wait_ms = agora − enqueued_at` por lease, profundidade/
mais-antigo, e agregação por `(origin, challenge_kind)` — tudo calculável de
`LeaseView`+`AuditRecord` sem novo campo sensível **[P]**.

### 7.2 Limiares propostos (pontual × sistêmico) [P — calibrar com o operador]

Nenhum limiar abaixo está implementado; são ponto de partida para decisão,
não alarme ligado:

| Sinal | Pontual (esperado) | Sistêmico (suspeitar) |
|---|---|---|
| `wait_ms` do item mais antigo | desafio humano resolve em minutos | > p.ex. 50% do TTL de pausa (default 600 s) com fila crescente |
| Profundidade (leases não-terminais aguardando humano) | 1–poucos, de Raptors distintos | crescimento monotônico ou concentração numa origem/`challenge_kind` |
| Taxa de `expired`/`failed` | rara | repetida na mesma origem (desafio não resolvível pelo canal atual) |
| `dropped_frames`/`coalesced_frames` (stream) | esporádico sob flood | sustentado ⇒ gargalo de I/O do canal humano ⇒ reforça §1.3 (não escalar supervisão) |

## 8. Checklist go/no-go para futura implementação [P]

Implementar a ponte-visual/fila só avança se **todos** os "go" forem verdadeiros;
qualquer "no-go" mantém o desenho atual (motor + `human_control` sem UI):

- [ ] **Decisão C3 registrada**: redirect "todas as abas" implementa-se ou aposenta-se
      (banner fora). Sem decisão, banner nasce desabilitado/rotulado como gap.
- [ ] **Auth da ponte definida**: quem aprova em nome de qual operador; entrega do
      token OOB com painel sem vazar para output/log; `busy`/`substituted` preservados.
- [x] **Gate cru fechado**: `protocol_send` (e tools de escrita do relay) recusados
      durante o lease — fechar H7-09 parcial antes de prometer "agente pausado".
      > Pós-`p4-relay` (`8304a9c`): fechado **no dispatch** (`GatedTab::protocol_send`,
      > `protocol_driver`, allowlist mínima; teste `protocol_send_gate`). Pós-`p4-core`
      > (`00ddb3e`): fechado também no `GuardedTabDriver::protocol_send`/`check_paused` e no
      > `RelayBrowser::check_lease` do `execute` aninhado (`nested_execute_gate` Chrome real).
      > Ressalva: `execute` real não é linkado nos testes do relay e `foreground`/`bringToFront`
      > não passam por `check_lease` (pré-existente, não dirige a página).
- [x] **B10 wired no stream**: nenhuma captura com campo revelado; teste com senha visível
      (feito na lane `p4-relay`, `8304a9c`: `FrameGate` + `stream_b10` em Chrome real; a
      composição interna do Chrome não é impedida, só a publicação do frame).
- [ ] **Observabilidade mínima**: `wait_ms`/aging/profundidade derivados de
      `LeaseView`+`AuditRecord` (sem campo novo sensível); limiares da §7.2 aceitos
      ou explicitamente adiados pelo operador.
- [ ] **Persistência decidida**: fila/audit em memória aceita (com perda em restart
      documentada) ou desenho persistente aprovado — sem persistir token/valor.
- [ ] **Native Messaging**: só com gatilho medido + ADR + bench vs relay (§4);
      sem gatilho = não adotar (nem a crate, nem qualquer lib nova deste documento).
- [ ] **Engines/pontes citadas**: nenhuma dependência nova sem spike no crivo §3
      (paridade/licença/custo) e gate P6-03 respeitado — Fase 6 continua gated.
- [ ] **Rename da extensão** ("OpenCode Browse" → nome de produto) decidido
      separadamente; não confundir com a versão `0.4.0` nem com este documento.
- [ ] **Escala**: texto do aviso §1.3 presente e não escondível onde houver
      qualquer superfície de supervisão; nada de stream contínuo como default.

## 9. Riscos, limitações e decisões pendentes do operador

### 9.1 Riscos/limitações [C]/[P]

- **Contaminação de estado** se (c) for implementado como ponte de perfis:
  misturar cookies/sessão do Raptor com o perfil do operador destrói o
  isolamento provado (processo-por-Raptor) e o modelo de egresso. A spec §6
  proíbe essa migração justamente por isso.
- **Gargalo de supervisão**: stream contínuo de N Raptors multiplica
  I/O/CPU de frames; `StreamMetrics` já conta drops — supervisão em massa
  degrada o canal de intervenção que devia ser pontual.
- **Agente não-sandbox total durante o lease** (gate cru pendente) — risco de
  escrita concorrente enquanto o humano dirige, até o item da §8 ser fechado.
  > Pós-`p4-relay` (`8304a9c`): o dispatch recusa as tools de página durante o lease;
  > o risco residual é `execute` aninhado + `GuardedTabDriver` (core).
- **Restart perde leases/replay-cache/audit em memória**; fila persistente sem
  desenho vaza risco de persistir o que nunca pode ser persistido (token/valor).
- **Crates citadas não verificadas upstream nesta lane** (licença, manutenção,
  paridade): qualquer afirmação sobre elas além de "ausentes do lock" é hipótese.

### 9.2 Decisões pendentes (herda §9 de `RESEARCH-INTERVENTION-BRIDGE.md` + novos)

1. **Rename da extensão** para nome de produto (hoje "OpenCode Browse", manifest `0.4.0`) — C1.
2. **Redirect de transmissão completa** (gap C3): implementar ou aposentar o banner.
3. **Tabs viewer** de todas as abas numa superfície só (escopo/auth/streaming).
4. **Auth da ponte** (quem aprova) + **entrega do token OOB com painel**.
5. **Fila persistente vs. memória** e retenção de audit.
6. **(novo) Native Messaging**: gatilho/ADR ou arquivar a ideia (§4).
7. **(novo) Limiares de observabilidade** (§7.2): calibrar pontual × sistêmico ou
   aceitar operar sem alerta derivado.
8. **(novo) Fates das pontes citadas** (§3): watchlist apenas, ou spike pontual
   nomeado (com crivo) — default: watchlist.

## Referências

Locais (não editados por esta lane): [`RESEARCH-INTERVENTION-BRIDGE.md`](RESEARCH-INTERVENTION-BRIDGE.md),
[`PRODUCT-VISUAL.md`](PRODUCT-VISUAL.md), [`HUMAN-CONTROL.md`](HUMAN-CONTROL.md),
[`SECURITY.md`](SECURITY.md), [`CDP-LIMITS.md`](CDP-LIMITS.md), [`INTEGRATION.md`](INTEGRATION.md),
[`RUST-ENGINES.md`](RUST-ENGINES.md), [`RESEARCH-SYNTHESIS.md`](RESEARCH-SYNTHESIS.md).

Método/verificação desta lane [E]: leitura de `rust/Cargo.toml`, `rust/Cargo.lock`,
`package.json`, `public/manifest.json`; grep por
`chromium-bridge|cdp-browser-lite|rustenium|firefox_webdriver|chrome_native_messaging|nativeMessaging|connectNative`
em `Cargo.toml`/`Cargo.lock`/`manifest.json`/`src/`/`rust/crates/` (vazio);
estrutura de `AuditRecord`/`LeaseView`/`StatusEvent` (`rowser-stream/src/state.rs`),
`VaultAuditRecord` (`rowser-vault/src/audit.rs`), `FlareEvent`/`EventLog`
(`rowser-flare/src/audit.rs`), `StreamMetrics` (`rowser-stream/src/server.rs`),
`wait_ms()` (`browse-page/src/challenge.rs`), `EXTENSION_PROTOCOL_VERSION`
(`browse-relay/src/protocol.rs`) e crates presentes em `rust/crates/`.
Nenhuma fonte externa foi consultada para as crates citadas — ausência upstream
é limitação declarada, não evidência de qualidade (§9.1).

## Próximo passo

Operador decide os itens da §9.2 (começando pelo gap C3 e pelo gate cru da §8);
só então prototipar a fila-visual sobre `human_control`/`request_flare`/
`vault_fill`/`vault_totp` já existentes. Até lá, este documento é a spec da
fronteira — não uma promessa de UI, de Native Messaging ou de engine nova.
