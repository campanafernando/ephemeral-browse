# Rowser — Flare: túnel, auditoria e concorrência (P4-03/P4-06/P4-07)

> **Status (2026-12-15, lane `p4-flare-core`):** os três itens estão fechados **no nível do crate
> `rowser-flare`** com testes, e o que depende do relay/stream fica registrado como gap honesto
> (§6). Base `rowser-integration` @ `c0f7030`; worktree `/tmp/opencode/p4-flare-core`; sem
> commit/push/merge/deploy. Nenhum outro crate, doc ou o relay vivo foi tocado.
>
> Evidência marcada como **[E]** medida nesta lane, **[C]** lida no código, **[P]** proposta.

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
| **P4-04 B10 no stream/captura** | o helper `browse_page::refuse_if_password_revealed` existe (`browse-page/src/secret.rs:539`) e é consultado por screenshot/pdf/recording/HAR/eval, mas **não** pelo frame hub/screencast do `rowser-stream`; pixel não é redigido | senha revelada aparece no vídeo/stream humano | consultar B10 antes de enquadrar/gravar; teste com Chrome headless |
| **P4-05 wiring `request_flare`** | a tool (`browse-relay/src/rowse.rs:3127-3190`) forja um token interno best-effort (`mint_flare_token`, `rowse.rs:3113`) e delega ao `run_handoff` (`presentation.rs:335`), **não** ao ator nativo `rowser-stream`; a tool `human_control` (`browse-relay/src/human_control.rs:376`) é um caminho paralelo | dois sistemas HITL divergindo; auditoria não integrada | uma lane de relay para unificar `request_flare` ↔ `HumanControl` e plugar o `EventLog` |
| **Gate `protocol_send` no dispatch** | `GatedTab::protocol_send` delega cru (`rowser-stream/src/gate.rs:91`); o relay usa o driver raw (`browse-relay/src/rowse.rs:428-430`) | pausa ≠ sandbox: agente ainda manda CDP cru durante a pausa | fechar o gate no dispatch do relay, não só na superfície semântica |
| **Ator unificado `rowser-flare` ↔ `HumanControl`** | duas implementações de token/lease; o bind do flare não tem `challenge_id` (HUMAN-CONTROL §3) | divergência de TTL/replay/revogação | decidir o dono único (crate `rowser-stream`) e reduzir o outro a adapter |
| **Crash/reaper durável** | RAII não roda em crash; registry e audit em memória; restart perde tudo | túnel/lease “fantasma” após restart do relay | lease durável no supervisor/relay com expiração por TTL |
| **WebRTC/QUIC** | só ADR-2 (`docs/rowser/ROADMAP.md:220`, P4-08) | latência/qualidade do WS/JPEG | não iniciar sem medição que reprove o stream atual |
| **Auditoria integrada no relay/MCP** | `EventLog` do crate não é consumido pelo relay; `human_control` tem audit próprio em memória | trilha incompleta no caminho real | sink único com ids (raptor/hunt/session) quando o ator unificar |
| **TTL do token × pausa** | 60 s default × 600 s de pausa | token expira no meio do handoff | renovar no connect ou alinhar knobs |
| **Chave/replay** | chave HMAC do chamador (`rowse.rs:3107`), replay cache em memória | restart zera replay; rotação manual | `rowser-vault`/OpenBao + cache durável |

## 7. Próximo passo

1. Integrar esta lane e rodar o gate do workspace no orquestrador (não aqui).
2. Lane de relay: **B10 primeiro** no stream/gravação; depois unificar `request_flare` ↔
   `HumanControl`; depois o gate `protocol_send` no dispatch.
3. Reaper durável no supervisor quando o ator for único.
4. WebRTC/QUIC só com medição que reprove o transporte atual (P4-08).
