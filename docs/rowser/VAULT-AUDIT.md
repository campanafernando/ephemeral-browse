# VAULT-AUDIT — P5-09 registry/restart + P5-10 audit ids Swarm

> Lane `p5-vault` (Fase 5 residual, paralela à Fase 3), base `9d9e5f6`
> (`rowser-integration`), branch `p5-vault-res`. Commit local desta lane: ver
> `git log -1 p5-vault-res` (report externo carrega o SHA). Sem push/deploy.
> PT-BR; ids EN; sem segredo/PII.

## 1. Estado medido @ `9d9e5f6` (antes desta lane)

| Peça | Onde mora | Estado medido |
|---|---|---|
| `SecretRegistry` vivo no relay | `browse-core/src/lib.rs:237` (`pub mod secrets` inline) | `Mutex<HashSet<String>>` com **strings em claro**; `register(value: &str)` `:249` copia; `values()` `:260` clona todas; **sem `Drop`, sem zeroize, sem clear/evict de valores** (só `forget_password_target` p/ alvos B10). Importado em `browse-page/src/secret.rs:15`. |
| Escopo por aba (vivo) | `browse-core/src/lib.rs:294` `tab_registry` | Registry criado sob demanda no `TabState` da aba (`get_or_insert`); comentário `:220-222`: vive no `TabState`, cai com a aba ou com restart do relay, nunca scrub outra aba. Escopo = aba; **sem dimensão Raptor** e sem wipe no drop (free de `String` ≠ zeroize). |
| Consumo no relay | `browse-relay/src/serve.rs:75` `tab_secret_registry` + `:80` `scrub_output` | Scrub por aba antes de log/cliente. Correto no escopo aba; herda o não-zeroize acima. |
| `SecretValue` (rowser-vault) | `rowser-vault/src/secret.rs:13` | `Vec<u8>` com zeroize no `Drop` (`:81` pós-lane) e `Debug` redigido. **Nenhum registry existia em `rowser-vault`** antes desta lane. |
| Log do relay | `browse-relay/src/log.rs:18` `relay_log` | Linha livre `evento key=value …` por evento, campos `&[(&str, Value)]` livres, truncada em 64k chars (`:33`). **Nenhum id Swarm estrutural, nenhum tipo de audit.** |
| Audit existente | `rowser-flare/src/audit.rs:92` | Campos fechados p/ **pausas Flare** (raptor/hunt/origin/ttl), não p/ vault/fill; dívida `expect` em `:177` registrada no handoff da Fase 3. Não consumido pelo relay (P4-05). |
| `VaultUnavailable` | `rowser-vault/src/openbao.rs:49` | Tipo fechado; `RetryPolicy::backoff_after` `:95` (dobra, cap 5s); `read_kv` tenta até `max_attempts` (`:209-220`). Testes fake-vault loopback já existentes (`openbao_retries_with_backoff_and_then_succeeds`, `openbao_timeout_is_unavailable_…`). Nenhum `OpenBaoClient` em `browse-relay`/`browse-page` (resolver é do painel) → backoff é **crate-level**, não ponta-a-ponta relay↔OpenBao. |

## 2. P5-09 — registry por Raptor/tab + zeroize/drop + durabilidade

Implementado em `rowser-vault` (arquivos owned da lane; `browse-core` fora do
escopo — ver gap G1):

- `ScopedSecretRegistry` (`rowser-vault/src/registry.rs:61`), chave
  `(raptor_id, tab_id)`: `register` `:77`, `clear_tab` `:101` (fecha/evicta a
  aba), `clear_raptor` `:110` (fecha o Raptor), `entry_count`, `scope_count`,
  `redact_text` (só o escopo exato), quotas `MAX_ENTRIES_PER_TAB=64` /
  `MAX_SCOPES=4096` (fail-closed, sem evict silencioso de entrada viva).
- Zeroize em três pontos: (i) cada entrada é `SecretValue` (drop zera);
  (ii) `clear_*` chama `SecretValue::zeroize()` (`secret.rs:51`, novo) em
  cada entrada **antes** de remover do mapa (`registry.rs` `wipe_scopes`);
  (iii) `Drop` do registry (`registry.rs:161`) zera tudo e limpa o mapa.
  Erros são labels estáticos (`RegistryError`); `Debug` imprime só
  contagens + durabilidade — nunca valor nem escopo.
- **Decisão de durabilidade (explícita): memória apenas.**
  `REGISTRY_DURABILITY = "memory-only-lost-on-process-restart"`
  (`registry.rs:32`). Nada de segredo em disco. Restart do processo (ou drop
  do registry) perde todas as entradas: a janela de scrub fecha até novo
  fill/register, e o consumidor é avisado por esta constante + este doc.
  Risco aceito e documentado, como pede o ROADMAP P5-09.
- Prova: `rowser-vault/tests/registry_zeroize.rs` (3 testes) —
  `registry_zeroize_scoped_by_raptor_and_tab` (isolamento aba×aba e
  Raptor×Raptor, dedupe, `Debug` limpo, clear_tab/clear_raptor seletivos,
  valor irrecuperável após wipe), `registry_zeroize_drop_loses_everything`
  (shape pós-restart começa vazio), `registry_zeroize_rejects_bad_scope_and_empty_value_without_echo`.

## 3. P5-10 — auditoria com ids Swarm (campos fechados)

- `VaultAuditRecord` (`rowser-vault/src/audit.rs:168`): conjunto fechado —
  `event` (enum `VaultAuditEvent` `:54`), `raptor_id`, `session_id`,
  `hunt_id`, `imprint_id` (tokens validados `[A-Za-z0-9._:-]`, ≤128),
  `tab_hash` e `jti_hash` (SHA-256 truncado 16 hex com prefixo de domínio;
  `jti_hash` raw em `:42`), `reason` (enum fechado `:93`, com
  `from_openbao` mapeando `OpenBaoError` sem copiar texto). **Não há campo
  livre**: segredo, código TOTP, texto, cookie e token não têm onde entrar.
- Hash no mint: `CapabilityBind::jti_hash` (`capability.rs:99`) +
  delegações em `IssuedCapability` (`:234`) e `VerifiedCapability` (`:263`) —
  o `jti` bruto segue privado/redigido em `Debug`; só o hash sai.
- `from_field_pairs` (`audit.rs:290`): reconstrói a partir de pares
  renderizados aceitando **só** as chaves conhecidas; chave extra
  (`secret`/`value`/`token`/`password`/`totp`/`cookie`/…) →
  `AuditError::UnknownField` sem ecoar; duplicada → `DuplicateField`.
- Helper no relay: `browse_relay::log::relay_audit` (`log.rs:59`) emite
  `vault_audit event=… raptor_id=… …` via `relay_log` existente (mesmo cap
  64k; valores são tokens validados/hashes, nunca whitespace-bearing).
- Prova: `browse-relay/tests/audit_ids.rs` (4 testes) —
  `audit_ids_line_contains_swarm_ids_and_jti_hash_without_secrets`,
  `audit_ids_relay_helper_writes_the_closed_line_to_the_log_file` (linha
  real no arquivo de log via `set_path`),
  `audit_ids_rejects_extra_fields_and_bad_ids_without_echo`,
  `audit_ids_vault_unavailable_reason_and_backoff_are_metadata_only`
  (reason fechado + `RetryPolicy` dobrando/cap no nível de política).
- **Wiring pendente (honesto):** `rowse.rs`/dispatch do `fill_secret` **não**
  emite estes records ainda — `rowse.rs` é owned da lane paralela p3-core e
  ficou intocado por contrato. A API (`VaultAuditRecord` + `relay_audit` +
  `jti_hash` nas capabilities) está pronta p/ a wave seguinte plugar no
  mint/fill. Não está fingido como fechado ponta-a-ponta.

## 4. Parked (não iniciado, por contrato/decisão)

- **P5-07 OTP IMAP/webhook: parked.** Exige credencial de mailbox humana via
  gate `handoff` (nunca chat). Nenhum código iniciado; nenhum segredo tocado.
- **P5-08 `proxyRef`: parked, decisão mantida.** Resolver real/bind segue
  **não** aberto; fail-closed com binding `https://proxy.invalid`
  (`browse-relay/src/rowse.rs:137`, `PROXY_REF_ORIGIN`) é o contrato até o
  operador decidir abrir. Nada alterado nesta lane.
- **`VaultUnavailable` backoff ponta-a-ponta:** coberto em nível de crate
  (fake vault loopback no `openbao.rs` + política assertada em
  `audit_ids`). Relay↔OpenBao real não exercitado (sem OpenBao vivo
  autorizado; relay nem instancia o cliente) — residual registrado.

## 5. Evidência (gates desta lane)

Ambiente: `CARGO_TARGET_DIR=/tmp/opencode/target-p5-vault`, `HOME` de teste
`/tmp/opencode/home-p5-vault`, `CARGO_BUILD_JOBS=2`, logs em
`/tmp/opencode/p5-vault-logs/`. Base `9d9e5f6`.

| Gate | Comando | Resultado |
|---|---|---|
| F | `cargo fmt --all -- --check` | exit 0 (`fmt-check.log`) |
| G1 | `cargo clippy -p rowser-vault -p browse-relay --all-targets --locked -- -D warnings` | exit 0 (`clippy.log`) |
| T1 vault | `cargo test -p rowser-vault --locked -- --test-threads=1` | **61 passed / 0 failed** (52 unit + 3 `registry_zeroize` + 6 `rfc6238`) (`test-rowser-vault.log`) |
| T1 audit | `cargo test -p browse-relay --test audit_ids --locked -- --test-threads=1` | **4 passed / 0 failed** (`test-audit-ids.log`) |
| Regressão | `cargo test -p browse-relay --test rowse_tools --locked -- --test-threads=1` | **20 passed / 0 failed** (`test-rowsetools.log`) |

Sem Chrome/relay vivo/segredo real nesta lane (testes headless de crate +
arquivo de log temporário próprio). Nenhum `unsafe` novo, nenhum
`unwrap`/`expect` em produção, nenhuma lib nova, `Cargo.toml`/`Cargo.lock`
intocados.

## 6. Gaps / limitações / riscos

- **G1 (P5-09 wiring):** o caminho vivo de scrub continua no
  `browse_core::secrets::SecretRegistry` (`lib.rs:237`, `String`s sem
  zeroize, escopo só-aba). `ScopedSecretRegistry` (Raptor+tab, zeroizing) é
  a API substituta pronta, **não plugada**. Próxima wave: lane dona de
  `browse-core`/`browse-page` troca o registro (ou adapta `tab_registry`)
  consumindo `(raptor_id, tab_id)` + `clear_tab` no fechamento da aba.
  Até lá, o risco herdado permanece: bytes de `String` podem sobreviver no
  heap após free.
- **G2 (P5-10 wiring):** nenhum record é emitido pelo dispatch vivo
  (`rowse.rs` intocado). Ids Swarm (session/hunt/imprint) ainda não fluem
  p/ o fill no relay; quando fluírem, plugar `relay_audit` no mint
  (`jti_hash` já exposto) e no sucesso/recusa do fill.
- **G3:** hash truncado de 16 hex (64 bits) é correlação, não prova — colisão
  deliberada é possível em tese; suficiente p/ audit/log, não usar como
  autenticação.
- **G4:** ids Swarm fora do charset `[A-Za-z0-9._:-]`/≤128 são recusados
  (fail-closed); se um produtor emitir outro formato, a wave de wiring deve
  normalizar antes, nunca afrouxar o log.
- **G5:** quotas do registry são fixas (64/aba, 4096 escopos); estouro
  recusa o registro (o fill que depender dele deve falhar fechado, a
  desenhar na wave de wiring).
- **G6:** `redact_text` do novo registry só trata valores UTF-8 válidos
  (bytes não-UTF-8 não aparecem em texto); formulários JSON/URL-escaped
  seguem cobertos hoje só pelo registry vivo do `browse-core`
  (`forms_of`) — a troca do G1 precisa portar essa cobertura.
- **G7:** P5-07/P5-08 parked (§4); P6-03 intocado; Fase 5 **não** fechada.

## 7. Próximo passo

Wave seguinte (lane relay/`rowse.rs` + `browse-core`): (1) plugar
`ScopedSecretRegistry` no lugar do `HashSet<String>` vivo com `clear_tab` no
close e cobertura `forms_of`; (2) emitir `VaultAuditRecord` no mint/fill via
`relay_audit` com os quatro ids Swarm; (3) decidir P5-08 com o operador e
credenciar P5-07 via `handoff` — sem reabrir nada aqui por conta própria.
