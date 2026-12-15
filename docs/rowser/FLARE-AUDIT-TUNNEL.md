# Rowser — Flare: túnel, auditoria e concorrência (P4-03/P4-06/P4-07) + relay (P4-04/P4-05)

> **Status (2026-12-15):** P4-03/P4-06/P4-07 fechados no crate `rowser-flare` (lane
> `p4-flare-core`, base @ `c0f7030`). A lane `p4-relay` (§8) fechou os gaps de relay: B10 no
> stream (P4-04), `request_flare` ↔ `HumanControl` unificado com auditoria integrada
> (P4-05/P4-07), gate `protocol_send` no dispatch, reaper durável e o `expect` do
> `audit.rs`. WebRTC/QUIC segue **não iniciado** (só gatilho ADR-2). Sem push/merge/deploy; o
> relay vivo `:19988` e o browser do operador não foram tocados.
>
> Evidência marcada como **[E]** medida, **[C]** lida no código, **[P]** proposta.

## 1. Medido [E]

Comandos (cwd `rust/`, `CARGO_TARGET_DIR=/tmp/opencode/target-p4-flare`, `CARGO_BUILD_JOBS=2`,
toolchain 1.99.1):

```bash
cargo test -p rowser-flare --locked -- --test-threads=1
cargo clippy -p rowser-flare --all-targets --locked -- -D warnings
cargo fmt -p rowser-flare -- --check
```

| Gate | Resultado |
|---|---|
| test | **46 passed, 0 failed**: 4 unit (token) + 6 `audit` + 4 `flare_concurrency` + 9 `pause` + 12 `token` + 11 `tunnel` |
| clippy `-D warnings` | 0 warnings |
| fmt `--check` | limpo |

Arquivos desta lane:

| Arquivo | Estado |
|---|---|
| `rust/crates/rowser-flare/src/tunnel.rs` | novo (P4-03) |
| `rust/crates/rowser-flare/src/audit.rs` | novo (P4-06) |
| `rust/crates/rowser-flare/src/pause.rs` | refatorado para os dois módulos + `hunt_id`/registry no `RaptorConfig` |
| `rust/crates/rowser-flare/src/lib.rs` | re-exports aditivos (`EventContext`, `Tunnel`, `TunnelRegistry`) |
| `rust/crates/rowser-flare/tests/tunnel.rs` | novo, 11 testes |
| `rust/crates/rowser-flare/tests/audit.rs` | novo, 6 testes |
| `rust/crates/rowser-flare/tests/flare_concurrency.rs` | novo, 4 testes |

`tests/pause.rs` e `tests/token.rs` existentes seguem verdes **sem edição**: a API pública antiga
(`EventLog`, `FlareEventKind`, `TunnelHandle`, `RaptorConfig::with_log`, …) continua re-exportada.

## 2. P4-03 — ciclo de vida do túnel (fechado no crate)

`src/tunnel.rs`:

- `Tunnel` é o dono RAII: `Drop` fecha a flag compartilhada e, se registrado, remove a entrada do
  registry. `TunnelHandle` é a **vista** clonável: `is_closed`, `origin`, `deadline`, `is_expired`,
  `remaining`. `Debug` das duas é metadata-only (origem, flag, deadline), sem token.
- `TunnelRegistry` (supervisor): `register(origin, ttl) -> Tunnel`, `reap_expired(now) ->
  Vec<TunnelHandle>` (fecha e devolve as vazadas para auditoria), `live()`. Não cria task: quem
  dirige o reaper é o dono do registry.
- `RaptorConfig::with_tunnel_registry(Arc<TunnelRegistry>)` registra o túnel do ator com
  `ttl = pause_timeout`; `drop(tunnel)` o remove em toda saída. O deadline é sempre `now +
  pause_timeout`, então o ator normalmente fecha antes do reaper.

Fechado em todos os caminhos [E] (`tests/tunnel.rs`): resolve, timeout (tempo virtual), drop do
resolver, drop do `RaptorHandle`, `shutdown`, drop do `FlareRequest` (= cancel), registry reaper e
debug metadata-only. Depois de cada caminho: `is_closed == true`, ator `Ready`/`Closed`, sem handle
ou stream órfão observável.

**Limite honesto:** RAII não roda em crash, `SIGKILL` ou restart do processo. O registry vive no
mesmo processo, então também morre com ele; ele cobre ator travado/leaked, não durabilidade. Reaper
durável precisa de dono no supervisor/relay (ex.: lease no banco/arquivo) — **gap aberto** (§6).

## 3. P4-06 — auditoria (fechado no crate)

`src/audit.rs`: `EventContext { raptor_id, hunt_id: Option, origin: Option, ttl_seconds: Option }`,
`FlareEvent { …, kind, at: Instant, at_unix_ms }`, `EventLog::{record, push (legado), snapshot,
clear, lines}`. Conjunto de campos **fechado**: `raptor_id`, `hunt_id`, `origin`, `ttl_seconds`,
`event`, `outcome`, `at_unix_ms` — não há campo para token, código, texto digitado, cookie ou
conteúdo de página, então esses valores não entram por esta API.

Eventos emitidos pelo ator: `opened` (túnel criado), `paused`, resolução `resumed`/`timed_out`/
`cancelled`, e `closed` na saída do ator (inclusive panic → `Failed`). `outcome` é
`resumed|timeout|cancelled` (o mesmo vocabulário de produto do P4-05). `ttl_seconds` vem de
`FlareIssuer::ttl()`; `hunt_id` é opcional (`RaptorConfig::with_hunt_id`).

Cobertura [E] (`tests/audit.rs`): campos presentes em abrir/resolver; um outcome por pausa para
cancel/timeout/shutdown; `closed` por último; linha JSON só com as 7 chaves; canário do token e do
`jti` nunca aparece nas linhas; `FlareResolver` em debug só mostra `pending`; label de trabalho fica
fora da linha.

**Limites honestos:** log em memória (restart perde tudo), sem sink/arquivo/export; `at` monotônico
ordena, `at_unix_ms` é relógio de parede; o `jti` aparece no `Debug` do `FlareRequest`/`IssuedFlare`
via `bind` (é id de replay, não credencial, e não vai para a linha de auditoria).

## 4. P4-07 — concorrência e TTL (fechado no crate)

`tests/flare_concurrency.rs`, tudo com `#[tokio::test(start_paused = true)]` e `advance` (sem sleep
real):

- 3 Raptors no mesmo Hunt: A em Flare, B e C completam 3 unidades cada; A continua pausado; resume
  virtual; token de A verifica 1× e replay é recusado.
- Decisões independentes: A resume, B cancel, C timeout (50 ms virtuais) no mesmo teste.
- Failpoint: drop do `FlareRequest` (resolver + handle) → `Cancelled`, túnel fechado, registry
  volta a 0, ator `Ready`.
- Consistência de auditoria em 3 rodadas: por Raptor `opened < paused < 1 resolução < closed`, com
  `hunt_id`/`origin`/`ttl` corretos na resolução.

**Limite honesto (TTL × pausa):** o token usa relógio de parede (`unix_now`, TTL default 60 s,
máx 300 s) e a pausa usa tempo monotônico (default 600 s). O teste virtual não move o relógio do
token; o limite do token é coberto em `tests/token.rs` (borda de expiração, replay, cache cheio).
Em produção o token pode expirar enquanto a pausa continua: renovar no connect ou alinhar os knobs
segue decisão de produto.

## 5. Decisões

| Decisão | Por quê |
|---|---|
| `Deadline` no túnel = `pause_timeout` | uma autoridade só para o fim da pausa; o reaper é rede de segurança, não um segundo timeout concorrente |
| Registry sem task própria | evita timer órfão e mantém o crate testável; o supervisor decide a cadência do reaper |
| `reap_expired` devolve handles | o supervisor consegue auditar a expiração sem o crate impor um sink |
| Campos de auditoria fechados, sem `serde_json::Value` livre | impede PII/segredo por acidente; `deny_unknown` é estrutural |
| Variantes antigas preservadas + `Opened` | compatibilidade dos testes/consumidores atuais; o evento de abertura do túnel é explícito |
| `ttl_seconds` do issuer (não do bind) | mesmo valor que o token carrega; `exp_unix` já está no bind verificado |
| `protocol_send`/B10/relay **fora** desta lane | escopo crate-level; documentados como gaps com `file:line` |

## 6. Gaps / limitações (não fingir fechado)

| Gap | Estado real [C] | Risco | Próximo passo |
|---|---|---|---|
| ~~**P4-04 B10 no stream/captura**~~ | **fechado na lane `p4-relay`** (§8): `FrameGate` no `rowser-stream`; o relay injeta o guard B10 antes de registrar e por frame; teste Chrome real `stream_b10` | pixel não é redigido, mas nenhum frame sai enquanto revelado | revisar custo do check por frame quando houver alvo de senha |
| ~~**P4-05 wiring `request_flare`**~~ | **fechado na lane `p4-relay`** (§8): `FlareActor` único (`HumanControl` + `EventLog` + journal); `request_flare` de Raptor usa o lease; `run_handoff` legado só para não-Raptor/extension | — | manter o adapter legado até a extensão migrar |
| ~~**Gate `protocol_send` no dispatch**~~ | **fechado na lane `p4-relay`** (§8): `GatedTab::protocol_send` checa o lease; `protocol_driver` recusa; gate de dispatch no relay com allowlist; teste `protocol_send_gate` | `execute` aninhado ainda alcança page tools (limite §8.4) | estender ao `GuardedTabDriver` do `browse-core` numa lane dona |
| ~~**Ator unificado `rowser-flare` ↔ `HumanControl`**~~ | **fechado na lane `p4-relay`** (§8): dono único = `rowser-stream::HumanControl`; `EventLog` do `rowser-flare` é a trilha do flare; token do flare fica out-of-band | TTL do token × pausa segue em aberto (linha abaixo) | reduzir o `pause.rs` do crate a adapter se ninguém mais usar |
| ~~**Crash/reaper durável**~~ | **fechado na lane `p4-relay`** (§8): `PauseJournal` atômico 0600 + reap no startup/tick/status; `destroy_raptor` limpa | arquivo local, single host, sem relógio distribuído | reaper no supervisor multi-host quando houver |
| **WebRTC/QUIC** | só ADR-2 (`docs/rowser/ROADMAP.md:220`, P4-08); **não iniciado** | latência/qualidade do WS/JPEG | não iniciar sem medição que reprove o stream atual |
| ~~**Auditoria integrada no relay/MCP**~~ | **fechado na lane `p4-relay`** (§8): `EventLog` + audit do `HumanControl` por lease, campos fechados, sem token; `flare_audit` expõe as linhas | — | sink externo (arquivo/export) quando o produto pedir |
| **TTL do token × pausa** | 60 s default × 600 s de pausa; no flare o token não é usado (card é a superfície) | token expira no meio do handoff em `human_control` | renovar no connect ou alinhar knobs |
| **Chave/replay** | chave HMAC em memória (`StreamKey`), replay cache em memória; restart invalida resume | restart zera replay; rotação manual | `rowser-vault`/OpenBao + cache durável |

## 7. Próximo passo

1. Integrar esta lane e rodar o gate do workspace no orquestrador (não aqui).
2. Lane de relay: **B10 primeiro** no stream/gravação; depois unificar `request_flare` ↔
   `HumanControl`; depois o gate `protocol_send` no dispatch.
3. Reaper durável no supervisor quando o ator for único.
4. WebRTC/QUIC só com medição que reprove o transporte atual (P4-08).

## 8. Lane `p4-relay` — gaps de relay fechados (2026-12-15)

Base `rowser-integration` @ `07b2f3c` (pós-merge p3-core/corpus/som/p5-vault); worktree
`/tmp/opencode/p4-relay`, branch `p4-relay`; `CARGO_TARGET_DIR=/tmp/opencode/target-p4-relay`;
Chrome headless próprio `/tmp/opencode/chrome/chrome-linux64/chrome`; logs
`/tmp/opencode/p4-relay-logs/`. Sem push/merge/deploy; relay vivo e browser do operador intocados.

### 8.1 Medido [E]

| Gate | Resultado |
|---|---|
| `cargo fmt --all -- --check` | limpo |
| `cargo clippy -p rowser-flare -p rowser-stream -p browse-relay --all-targets --locked -- -D warnings` | 0 warnings |
| `cargo test -p rowser-flare --locked -- --test-threads=1` | **46 passed, 0 failed** |
| `cargo test -p rowser-stream --lib --locked -- --test-threads=1` | **20 passed, 0 failed** |
| `cargo test -p browse-relay --test stream_b10 -- --test-threads=1` | **1 passed** (Chrome real) |
| `cargo test -p browse-relay --test flare_unified -- --test-threads=1` | **1 passed** |
| `cargo test -p browse-relay --test protocol_send_gate -- --test-threads=1` | **1 passed** (Chrome real) |
| `cargo test -p browse-relay --test durable_reaper -- --test-threads=1` | **2 passed** |
| `cargo test -p browse-relay --test human_control -- --test-threads=1` | **3 passed** (Chrome real) |
| `cargo test -p browse-relay --test rowse_e2e -- --test-threads=1` | **1 passed** (Chrome real; fluxo de flare estendido) |

### 8.2 P4-04 — B10 no stream

- `rowser-stream/src/server.rs`: trait `FrameGate` (`allow_frame` assíncrono, erro genérico) +
  `AllowAllFrames`; `FrameHub::spawn_for_tab_gated`/`spawn_for_tab_cropped_gated` e
  `StreamServer::register_tab_gated`/`register_tab_cropped_gated`. O gate roda **antes** da captura no
  poll de screenshot/crop (nenhum `Page.captureScreenshot` sai) e antes de publicar cada frame do
  screencast nativo. A API antiga sem gate foi mantida (delega com `None`).
- `browse-relay/src/human_control.rs`: `BrowsePageFrameGate` chama
  `browse_page::refuse_if_password_revealed(&ctx, tab)`; a recusa vira `StreamError::CaptureRefused`
  (`capture_refused`, Display genérico, sem valor/HTML). O `take_over`/`take_over` contínuo também
  consulta o guard antes de criar lease/stream. `browse-page` passou de dev-dependency para
  dependency do `browse-relay` (wiring necessário; nenhuma lib nova, `Cargo.lock` inalterado).
- Decisão: recusa por frame (o stream volta quando o campo é re-mascarado), e recusa dura no
  register. No screencast nativo o Chrome já compôs o frame internamente; o gate limita a
  **publicação**, não a composição. Semântica de captura do crop é a mais fechada.

### 8.3 P4-05/P4-07 — `request_flare` ↔ `HumanControl` unificado

- `FlareActor` (`browse-relay/src/human_control.rs`): dono único do HITL por relay =
  `rowser_stream::HumanControl` (lease/challenge/TTL/revogação/token out-of-band), com
  `EventLog` do `rowser-flare` (campos fechados) e `PauseJournal` (durabilidade). Métodos:
  `begin_at`, `take_over`, `resume`, `cancel`, `timeout`, `reap_due`, `record_outcome`.
- `request_flare` em tab Raptor usa `run_flare`: cria lease, audita `opened`/`paused`, mostra o card
  in-tab (superfície humana), corre card × evento terminal do lease e resolve uma vez:
  `continued → resume → resumed`, `timeout → timeout`, `cancelled/closed/released/revoked → cancelled`.
  `run_handoff` legado fica só para tab não-Raptor/extension; `mint_flare_token` foi removido.
  O token do flare nunca é retornado: fica no mapa out-of-band e é descartado no fim.
- `flare_audit(relay)` expõe as linhas do `EventLog` (metadata only). `rowse_e2e` agora mede o lease
  `paused`/`agent_paused`/`challenge_kind=flare` durante o `request_flare`, o gate `paused_for_human`
  no mesmo tab, o irmão rodando e o `timed_out` na auditoria, sem token.
- Decisão: o flare não abre o WS do `StreamServer`; o card in-tab é a superfície do `request_flare`
  e o lease é o que pausa o agente. O `human_control` continua sendo a superfície com stream.

### 8.4 Gate `protocol_send` no dispatch

- `rowser-stream/src/gate.rs`: `GatedTab::protocol_send` chama `check()` antes de delegar.
- `browse-relay/src/serve.rs` (dispatch): com lease humano ativo no tab, toda tool que dirige a
  página é recusada antes de marcar busy ou tocar o Chrome (`paused_for_human: …`). Allowlist:
  `human_control`, `tabs`, `status`, `lease`, `destroy_raptor`.
- `browse-relay/src/rowse.rs`: `protocol_driver` (raw CDP de ax/act/imprint) recusa durante a pausa;
  o driver ungated do stream/card humano não passa por ali. `destroy_raptor` cancela os leases do
  Raptor (`release_raptor`) e limpa o journal.
- Teste `protocol_send_gate` (Chrome real): durante o lease, `eval`/`ax_snapshot`/`act`/`navigate`
  são recusados com `paused_for_human` e a expressão canário **nunca** chega ao Chrome; irmão B
  responde; após release tudo volta e o canário roda. `GatedTab` com driver real: `protocol_send`
  recusado no lease, aceito após release.
- Limite honesto [C]: `execute` roda page tools em processo, fora do dispatch; o gate cobre os
  caminhos Rowser via `protocol_driver` e o dispatch HTTP/MCP, não `browse.eval` aninhado (o
  `GuardedTabDriver::protocol_send` do `browse-core` segue delegando como leitura).

### 8.5 Reaper durável

- `rowser-flare/src/journal.rs`: `PauseJournal` + `JournalEntry` (ids, origin, kind, ttl,
  deadline unix; **nenhum** campo de token/segredo/texto). Arquivo JSON único reescrito
  atomicamente (tmp no mesmo dir, 0600, fsync, rename, fsync do dir); put/remove/reap; arquivo
  corrompido carrega vazio em vez de derrubar o relay.
- Relay: `<state>/relays/<configured_port>/human-control-journal.json`; `put` no take_over,
  `remove` no release/cancel/timeout, reap no startup, tick de 15 s e em `status`; o reap audita
  `timed_out` e termina lease ainda vivo. Limites: FS local, single host, relógio do host, sem lock
  entre processos; após restart não há lease em memória para retomar (a chave HMAC era em memória),
  então entradas vivas só são mantidas até o deadline e então reaped.
- Teste `durable_reaper`: restart = nova instância relendo o arquivo; expirado reaped, vivo
  mantido, 0600, sem token/canário, arquivo truncado tolerado, reap idempotente.

### 8.6 `expect` do audit

- `rowser-flare/src/audit.rs` `EventLog::lines`: `expect` removido; linha que não serializa é
  pulada (`filter_map(...ok())`), API `Vec<String>` mantida. Clippy `-D warnings`: 0.

### 8.7 WebRTC/QUIC

**Não iniciado** (§4): só com o gatilho ADR-2 (medição que reprove o WS/JPEG). Nenhum código,
dependência ou doc de transporte novo nesta lane.
