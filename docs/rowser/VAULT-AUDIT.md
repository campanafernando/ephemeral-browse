# VAULT-AUDIT — P5-09 registry/restart + P5-10 audit ids Swarm

> Lane `p5-vault` (Fase 5 residual, paralela à Fase 3), base `9d9e5f6`
> (`rowser-integration`), branch `p5-vault-res`. Commit local desta lane: ver
> `git log -1 p5-vault-res` (report externo carrega o SHA). Sem push/deploy.
> PT-BR; ids EN; sem segredo/PII.
>
> **Atualização `p5-wiring` (base `9533637`):** G1/G2 fechados no caminho vivo
> (§2/§3). Commit local desta lane: ver `git log -1 p5-wiring` (report externo
> carrega o SHA).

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
- **Wiring vivo (p5-wiring, G1 fechado):** `browse_core::secrets::SecretRegistry`
  (`browse-core/src/lib.rs`) agora guarda os valores num `ScopedSecretRegistry`
  por instância de aba (chave `(raptor_id="tab", tab_id)` — componente Raptor
  fixo porque nem `TabState` nem o trait `Browser` expõem o Raptor da aba; o
  isolamento entre abas é por instância no `TabState` + chave do escopo).
  API pública intacta (`new/register/is_empty/values/redact_text/redact_value`,
  `password_targets/remember/forget` B10, `tab_registry/tab_values`); as formas
  de scrub `forms_of` (JSON/URL) seguem em `browse-core` sobre o novo
  `ScopedSecretRegistry::values_text` (`registry.rs`). Novos na superfície do
  registry vivo: `try_register` (fail-closed tipado: vazio/quota 64) e `clear()`
  (`clear_tab` do escopo + alvos B10, zera antes de remover). `register()` legado
  segue best-effort. Os fills (`fill_secret`/`vault_totp` e o adapter
  `blind_fill`) usam `try_register` **antes** de digitar: quota estourada recusa
  o fill com erro de label estático, sem o valor. Limpeza no close: o `Drop` do
  registry (com o `TabState`) zera via `ScopedSecretRegistry`; o dispatch limpa
  explicitamente no `tabs` close (`tab`/`tabs`) e o `destroy_raptor` limpa a aba
  do Raptor antes do disconnect (§3). Prova:
  `browse-relay/tests/vault_wiring.rs::vault_wiring_registry_scrubs_forms_isolates_tabs_quota_clear_and_b10`
  + regressões `rowse-vault registry_zeroize`, `browse-page --lib` (secret/B10)
  e `browse-core --lib`.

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
- **Wiring vivo (p5-wiring, G2 fechado):** o dispatch do relay
  (`browse-relay/src/serve.rs::call_tool_with_session`, helper
  `emit_vault_audit` + `crate::log::relay_vault_outcome`) emite um
  `VaultAuditRecord` por desfecho de `fill_secret`, `vault_fill` e `vault_totp`
  — sucesso (`vault.fill_succeeded`), erro do tool e recusas antecipadas
  (argumento/tab inválido, lease, pausa humana, aba busy, tool não registrada)
  como `vault.fill_refused` com `reason` do conjunto fechado mapeado por
  substring estática do texto já scrubbed (nunca copiando o texto). Ids:
  `session_id` da claim validada do header (presente só no caminho HTTP; o
  `call_tool` público usa claim ausente), `raptor_id` derivado da chave do
  driver direto da aba (`driver:cdp:<id>`) quando é aba Raptor, `tab_hash` do
  id numérico, `hunt_id`/`imprint_id` só quando os argumentos já os carregam
  (`hunt_id|huntId`, `imprint_id|imprintId` — nenhum produtor os emite hoje em
  fill; não inventados). `jti_hash` fica **omitido** neste caminho: nenhum
  `jti` chega ao dispatch (`ResolvedSecret` não o carrega; o mint vive no
  resolver/painel) — o helper aceita o hash quando um caminho o tiver.
  Ids fora do charset/limite do record são omitidos pelo setter, nunca ecoados
  (sessão válida pode ter até 256 chars no core; >128 cai fora do audit).
  O wipe de registry no close também é auditado (`vault.registry_cleared`):
  `tabs` close no dispatch e `destroy_raptor` em `rowse.rs` (sessão da
  task-local `SESSION`). Prova:
  `vault_wiring.rs::vault_wiring_dispatch_and_helper_audit_lines_carry_ids_without_canary`
  (relay real com stubs, arquivo de log real: 3 succeeded + 2 refused, zero
  canário/valor/seed/código/ref nas linhas `vault_audit`) + `audit_ids` (4).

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

## 5. Evidência (gates da lane p5-wiring)

Ambiente: `CARGO_TARGET_DIR=/tmp/opencode/target-p5-wiring`, `HOME` de teste
`/tmp/opencode/home-p5-wiring`, `CARGO_BUILD_JOBS=2`, logs em
`/tmp/opencode/p5-wiring-logs/`. Base `9533637`. (Gates da lane p5-vault em
`9d9e5f6`/`2f05c8d` seguem no seu report: 61 vault + 4 audit_ids.)

| Gate | Comando | Resultado |
|---|---|---|
| F | `cargo fmt --all -- --check` | exit 0 (`fmt-check.log`) |
| G1 | `cargo clippy -p browse-core -p browse-page -p browse-relay -p rowser-vault --all-targets --locked -- -D warnings` | exit 0 (`clippy.log`) |
| T1 | `cargo test -p rowser-vault --locked -- --test-threads=1` | **61 passed / 0 failed** (52 unit + 3 `registry_zeroize` + 6 `rfc6238` + 0 doc) (`test-rowser-vault.log`) |
| T1 | `cargo test -p browse-relay --test audit_ids --locked -- --test-threads=1` | **4 passed / 0 failed** (`test-audit-ids.log`) |
| T1 | `cargo test -p browse-relay --test vault_wiring --locked -- --test-threads=1` | **2 passed / 0 failed** (`test-vault-wiring.log`) |
| Regressão | `cargo test -p browse-relay --test rowse_tools --locked -- --test-threads=1` | **22 passed / 0 failed** (`test-rowsetools.log`) |
| Regressão rig | `cargo test -p browse-relay --test rowse_e2e --locked -- --test-threads=1` (Chrome container próprio, sem outra lane rodando) | **1 passed / 0 failed** (`test-rowse-e2e.log`) |
| Regressão | `cargo test -p browse-page --lib --locked -- --test-threads=1` | **114 passed / 0 failed** (secret/B10) (`test-browse-page-lib.log`) |
| Extra | `cargo test -p browse-core --lib --locked` | **20 passed / 0 failed** (`test-browse-core-lib.log`) |
| Extra | `cargo test -p browse-script --test execute_secret_guard --locked -- --test-threads=1` | **1 passed / 0 failed** (`test-execute-secret-guard.log`) |

Sem relay vivo do operador/segredo real/OpenBao vivo (relay de teste próprio
na porta efêmera + Chrome headless container só no `rowse_e2e`). Nenhum
`unsafe` novo, nenhum `unwrap`/`expect` em produção, nenhuma lib externa nova
(só o path dep `browse-core -> rowser-vault`, já no workspace; `Cargo.lock`
+1 linha de edge). Nenhuma tool/schema novo: contagens OFF 35/36 e ON 46/47
intactas por construção (diff sem spec/tool), com a superfície coberta pelos
testes `rowse_tools`/`browse-page --lib` acima. Arquivos proibidos intocados:
`browse-core/src/driver.rs`, `browse-relay/src/{browser,drivers,human_control}.rs`,
`rowser-stream/**`, `rowser-flare/**`, docs fora deste arquivo.

## 6. Gaps / limitações / riscos

- **G1 (fechado na p5-wiring, residuais):** o caminho vivo usa
  `ScopedSecretRegistry` (§2). Residuais honestos: (a) o componente Raptor da
  chave é a constante `"tab"` por instância — sem um Raptor id no
  `TabState`/`Browser`, um registry **compartilhado** `(raptor, tab)` com
  `clear_raptor` real não foi ligado; o isolamento aba×aba vem da instância
  por aba; (b) `values()` (API preservada) devolve cópias `String` em claro
  para quem já semeia redatores (capture) — essas cópias transitórias não são
  zeroized, como antes; o armazenamento scoped é zeroizing; (c) close por
  grupo/idle e o cleanup de hunt não chamam `clear()` explicitamente (só
  `tabs` close por `tab`/`tabs` e `destroy_raptor` o fazem) — nesses caminhos
  o wipe acontece no `Drop` quando o `TabState` retido (gone-tab) é liberado;
  (d) a listagem `tabs`/`status` agora scrubba com cada registry por vez (sem
  cópia mesclada), removendo o acoplamento de quota entre abas.
- **G2 (fechado na p5-wiring, residuais):** o dispatch emite por desfecho (§3).
  Residuais: (a) `jti_hash` omitido — nenhum `jti` chega ao dispatch; (b)
  `hunt_id`/`imprint_id` só quando os argumentos do fill já os carregam (hoje
  nenhum produtor os emite nesse caminho); (c) calls internas via `execute`
  não passam pelo dispatch do relay e não ganham a linha; (d) o `call_tool`
  público (sem header) audita sem `session_id` — só o caminho HTTP grava a
  claim; (e) o mapeamento de `reason` é best-effort por substring estática do
  texto scrubbed (recusas fora dos padrões caem em `invalid_request`).
- **G3:** hash truncado de 16 hex (64 bits) é correlação, não prova — colisão
  deliberada é possível em tese; suficiente p/ audit/log, não usar como
  autenticação.
- **G4:** ids Swarm fora do charset `[A-Za-z0-9._:-]`/≤128 são omitidos pelo
  setter do audit (fail-closed); sessão OpenCode >128 chars (válida no core
  até 256) não entra na linha `vault_audit`.
- **G5 (desenhado na p5-wiring):** quota 64/aba do registry vivo; os fills a
  recusam fail-closed antes de digitar (`try_register`). O `register()` legado
  (testes, seedings) segue best-effort e pode recusar em silêncio — quem
  depender de scrub garantido no caminho vivo deve usar `try_register`.
- **G6 (fechado na p5-wiring):** `values_text` + `forms_of` do adapter cobrem
  as formas JSON/URL no caminho vivo (provado em `vault_wiring`); valores
  não-UTF-8 seguem impossíveis no registry de texto do core (`&str`).
- **G7:** P5-07/P5-08 parked (§4); P6-03 intocado; Fase 5 **não** fechada.

## 7. Próximo passo

P5-09/P5-10 estão ligados no caminho vivo; o que resta é estrutural/fora
desta lane: (1) um `raptor_id` fluindo no `TabState`/`Browser` permitiria a
chave `(raptor, tab)` real + `clear_raptor`; (2) o mint trazer o `jti` ao
dispatch (`ResolvedSecret`/contexto) ligaria o `jti_hash` na linha do fill;
(3) audit também nos calls internos do `execute`; (4) decidir P5-08 com o
operador e credenciar P5-07 via `handoff` — sem reabrir nada aqui por
conta própria.
