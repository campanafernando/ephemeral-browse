# VAULT-AUDIT — P5-09 registry/restart + P5-10 audit ids Swarm

> Lane `p5-vault` (Fase 5 residual, paralela à Fase 3), base `9d9e5f6`
> (`rowser-integration`), branch `p5-vault-res`. Commit local desta lane: ver
> `git log -1 p5-vault-res` (report externo carrega o SHA). Sem push/deploy.
> PT-BR; ids EN; sem segredo/PII.
>
> **Atualização `p5-wiring` (base `9533637`):** G1/G2 fechados no caminho vivo
> (§2/§3). Commit local desta lane: ver `git log -1 p5-wiring` (report externo
> carrega o SHA).
>
> **Atualização `p5-docs` (Fase 5, 2026-12-15):** consolidação pós `p5-residual`
> (`eb72999`, merge `f800243`), `p5-otp` (`4bccc44`), `p5-openbao` (`1330317`,
> merge `8100619`) e reconcile `5b491e8` (stub do OpenBao com reason
> estrutural). **G1-a/b/c e G2-a/b/c fechados com limites honestos** (§2/§3/§6);
> OTP entregue crate-level e OpenBao resolver opt-in com backoff em fake (§4).
> **§12-5 medido tecnicamente com ressalvas; aceite formal = operador**; gate
> final isolado da fase @ `071aa87` (1273/0/2; F/G1/doc 0; 13 warnings) no §5.
> Sem push/deploy/merge.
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
| `VaultUnavailable` | `rowser-vault/src/openbao.rs:49` | Tipo fechado; `RetryPolicy::backoff_after` `:95` (dobra, cap 5s); `read_kv` tenta até `max_attempts` (`:209-220`). Testes fake-vault loopback já existentes (`openbao_retries_with_backoff_and_then_succeeds`, `openbao_timeout_is_unavailable_…`). Nenhum `OpenBaoClient` em `browse-relay`/`browse-page` (resolver é do painel) → backoff é **crate-level**, não ponta-a-ponta relay↔OpenBao. **Superado pela p5-openbao (§4):** ponta-a-ponta provado em fake loopback; OpenBao real não medido. |

## 2. P5-09 — registry por Raptor/tab + zeroize/drop + durabilidade

Implementado em `rowser-vault` (arquivos owned da lane p5-vault; o wiring em
`browse-core` veio depois, na p5-wiring, e os residuais na p5-residual — §2
abaixo; G1 fechado com limites no §6):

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
- **Residual G1 fechado (p5-residual `eb72999`, merge `f800243`):**
  - G1-a real: `Browser::raptor_id` (método default síncrono do trait, `None`
    nos fakes) + `RelayBrowser` derivando o Raptor da aba direta; `tab_registry`
    chaveia `(raptor_id, tab_id)` real com fallback `"tab"` só para aba
    não-Raptor/extensão; `clear_raptor` e `destroy_raptor` limpam **todas** as
    abas do Raptor e auditam `RegistryCleared` com o `raptor_id` real.
  - G1-c clear paths: o wipe+audit do close mora no tool `tabs`
    (`tab`/`tabs`/grupo/`idleMinutes`, inclusive close vindo de dentro do
    `execute`), com o escopo `(raptor, hunt, imprint)` capturado antes; o
    `reap_idle` do housekeeping idem; `destroy_hunt_raptor` wipeia+audita as
    abas do Raptor com `hunt_id` antes do disconnect; `Drop` segue como wipe
    final.
  - G1-b: `redact_text`/`redact_value` são zeroizing e não materializam mais
    `String` em claro dos valores; a API pública `values()` é preservada e
    documentada como cópia clara transitória (**limite**).
  - Prova: `vault_wiring`, `vault_residual` (novo), `registry_zeroize`,
    `rowse_e2e` em Chrome real headless próprio; `rowse-vault` 63/0,
    relay vault/audit/rowse_tools/vault_residual 33/0, `browse-page --lib`
    116/0, `browse-core --lib` 20/0, `browse-script` 19/0, `browse-relay --lib`
    220/1 ignored, `rowse_e2e` 1/0, F/G1 0 (report `p5-residual-report.md`).

## 3. P5-10 — auditoria com ids Swarm (campos fechados)

- `VaultAuditRecord` (`rowser-vault/src/audit.rs:168`): conjunto fechado —
  `event` (enum `VaultAuditEvent` `:54`), `raptor_id`, `session_id`,
  `hunt_id`, `imprint_id` (tokens validados `[A-Za-z0-9._:-]`, ≤256 desde a
  p5-residual; era 128 na entrega original),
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
- **Wiring vivo (p5-wiring; os pontos superados estão no residual abaixo):** o dispatch do relay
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
  (sessão válida pode ter até 256 chars no core; na época do wiring >128 caía
  fora do audit; o residual abaixo elevou o limite para 256).
  O wipe de registry no close também é auditado (`vault.registry_cleared`):
  `tabs` close no dispatch e `destroy_raptor` em `rowse.rs` (sessão da
  task-local `SESSION`). Prova:
  `vault_wiring.rs::vault_wiring_dispatch_and_helper_audit_lines_carry_ids_without_canary`
  (relay real com stubs, arquivo de log real: 3 succeeded + 2 refused, zero
  canário/valor/seed/código/ref nas linhas `vault_audit`) + `audit_ids` (4).
- **Residual G2 fechado (p5-residual `eb72999`):**
  - G2-a `jti_hash` real: `ResolvedSecret::jti_hash` (16 hex minúsculo validado,
    nunca `jti`/token/capability cru) preenchido pelo `HttpSecretResolver` a
    partir do payload `v1.<payload>.<mac>` quando é JSON base64url legível com
    `jti`; ausente/opaco → omitido, nunca inventado. O sink do fill e a linha
    `vault_audit` carregam `jti_hash=` quando existe.
  - G2-b ids Swarm reais: `relay::State.raptor_provenance` popula
    `hunt_id`/`imprint_id` no ponto real de criação do Raptor
    (`HuntChromeFactory::create`, `imprint_clone`) e remove no destroy; args
    validados têm precedência e nada é inventado. `MAX_AUDIT_ID_LEN=256`,
    alinhado a `browse_core::valid_session_id`.
  - G2-c execute interno + reason estrutural: `FillAuditSink`/`FILL_AUDIT`
    task-local em `browse-core`; o dispatch escopa o sink e um `execute` emite
    **1 linha por fill interno** (mesmos session/raptor/ids), sem linha própria.
    O `reason` é `VaultAuditReason` tipado no ponto de recusa
    (target/registry/capability/vault/invalid); o mapper por substring foi
    removido e a falha de mint separa `CapabilityRefused` de
    `VaultUnavailable`.
  - Prova: `vault_residual`, `vault_wiring`, `audit_ids`, `execute_fill_audit`
    (browse-script, sem Chrome), `http_resolver` e o `rowse_e2e` Chrome real
    acima. **Limites:** `values()` cópia clara preservada; provenance de hunt
    sem teste nomeado fora de Chrome; Raptor que crasha sem destroy mantém a
    entrada até restart (metadado); cadeia do fill provada em partes (sem e2e
    Chrome de fill por fixture http); recusas fora do fill caem em
    `InvalidRequest`/sem fact; `jti_hash` só quando o payload é legível.

## 4. Parked / entregue por item (decisões do operador preservadas)

- **P5-07 OTP IMAP/webhook: entregue crate-level (`4bccc44`, merge local).**
  `rowser-vault/src/otp/` (novo): `OtpResolver` com deadline total e ordem
  definida, `resolve_before_flare(hook)` chamando o Flare **1× só** na falha,
  `OtpCode` zeroizing sem `Display`/`Clone`, cache single-use por digest
  truncado (nunca o código), webhook HTTP (corpo ≤256 KiB zeroizado,
  redirect off) e IMAP sobre `ImapTransport` injetável, erros fechados sem
  URL/credencial/corpo/código. Prova: `otp_imap` 6, `otp_resolve` 5,
  `otp_webhook` 6, `rowser-vault` 89/0, F/G1 0 (report `p5-otp-report.md`).
  **Mailbox real = gate humano `handoff` (parked)**; wiring no
  `request_flare`/fill fica como API/documentação (sem tool nova; superfície
  35/36 OFF e 46/47 ON intacta). Detalhe/limites: [`OTP.md`](OTP.md).
- **P5-08 `proxyRef`: parked, decisão mantida.** Resolver real/bind segue
  **não** aberto; fail-closed com binding `https://proxy.invalid`
  (`browse-relay/src/rowse.rs:137`, `PROXY_REF_ORIGIN`) é o contrato até o
  operador decidir abrir. Nada alterado nesta fase.
- **OpenBao fora → `VaultUnavailable`: ponta-a-ponta em fake (p5-openbao
  `1330317`, merge `8100619`).** `OpenBaoSecretResolver` opt-in em
  `browse-relay/src/vault_resolver.rs` + `read_kv_text` no `rowser-vault`;
  labels estáveis `vault_unavailable`/`vault_forbidden`/`vault_not_found`/
  `vault_bad_response`; bindings validados na construção; zero fallback
  env/plaintext. Backoff/attempts medidos com fake OpenBao loopback
  (`vault_unavailable` 5/0), dispatch real com audit metadata-only
  `reason=vault_unavailable` (stub reconciliado com o reason estrutural em
  `5b491e8`), `audit_ids` 4/0, `rowser-vault` 61/0, F/G1 0 (report
  `p5-openbao-report.md`). **Limites:** resolver **não instalado por
  default** (produção segue o resolver do painel HTTP), sem OpenBao/TLS real,
  cópia transitória `String` em `read_kv_text`, bindings estáticos, sem
  reload/rotação em runtime. Smoke com OpenBao real = gate do operador
  (token só via vault/`fill_secret`).

## 5. Evidência (gates das lanes; totais dos reports, não é o gate final)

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

Totais das lanes de fechamento (cada um no seu report; não somar entre lanes,
bases/targets diferentes):

| Lane | Commit | Evidência medida |
|---|---|---|
| `p5-vault` | `2f05c8d` | `rowser-vault` 61/0; `audit_ids` 4/0; `rowse_tools` 20/0; F/G1 0 |
| `p5-wiring` | `0c1df3b` | `rowser-vault` 61/0; `audit_ids` 4/0; `vault_wiring` 2/0; `rowse_tools` 22/0; `rowse_e2e` 1/0 Chrome; `browse-page --lib` 114/0; `browse-core --lib` 20/0; `execute_secret_guard` 1/0 |
| `p5-residual` | `eb72999` | `rowser-vault` 63/0; relay vault/audit/rowse_tools/vault_residual 33/0; `rowse_e2e` 1/0 Chrome; `browse-page --lib` 116/0; `browse-core --lib` 20/0; `browse-script` 19/0; `browse-relay --lib` 220/1 ignored; F/G1 0 |
| `p5-otp` | `4bccc44` | `rowser-vault` 89/0 (+28 OTP); F/G1 0; `cargo check` core/relay 0 |
| `p5-openbao` | `1330317` | `vault_unavailable` 5/0; `audit_ids` 4/0; `rowser-vault` 61/0; `vault_wiring` 2/0 (regressão); F/G1 0 |

**Gate final isolado da fase @ `071aa87` (target `/tmp/opencode/target-final5`;
logs `/tmp/opencode/final-gate-p5/logs/`):** F 0; G1 workspace clippy
`-D warnings` 0; G2 workspace `--test-threads=1` Chrome pinado **EXIT 0,
1273 passed / 0 failed / 2 ignored** (97 binários + 14 doc-tests; 111 blocos;
+45 passed/+6 binários vs Fase 4 `1228`; `mcp_tools_list_counts_are_measured_per_surface_and_labs`
ok = 35/36 OFF / 46/47 ON; zero `FAILED/panicked/no Chromium found/skipping`);
`cargo doc --workspace --no-deps --locked` 0 com **13 warnings** (11
pré-existentes + 2 novos doc links privados `REGISTRY_RAPTOR_SCOPE` em
`browse-core`, não fatais); scan segredo/PII diff `6956257..071aa87` 0 hits
reais; relay vivo pid 558 intacto. Attempt 1 (`logs-attempt1/`) teve flake de
timing em `browse-capture --test live live_capture_tools` sob loadavg ~34
(`screenshotFallback` nulo; nenhum arquivo de capture/cdp tocado), retry
isolado 1/0 e attempt 2 completo acima. Fases 0/4/5/6 seguem não declaradas
fechadas (aceite formal do operador pendente).

## 6. Gaps / limitações / riscos

- **G1 (fechado com limites; p5-wiring + p5-residual `eb72999`):** o caminho
  vivo usa `ScopedSecretRegistry` com chave `(raptor_id, tab_id)` real (§2).
  Limites honestos: (a) `values()` (API preservada) devolve cópias `String`
  em claro para quem já semeia redatores (capture) — não são zeroized; o
  armazenamento scoped e os caminhos de scrub são; (b) a aba não-Raptor/
  extensão cai no componente fixo `"tab"`; o registry segue uma instância por
  aba (`TabState`), então `clear_raptor` num registry compartilhado wipeia
  todas as abas do Raptor, mas no processo vivo a instância é da aba; (c)
  durabilidade é memória apenas (`REGISTRY_DURABILITY`): restart perde o
  registry e reabre a janela de scrub até novo fill; (d) a listagem
  `tabs`/`status` scrubba com cada registry por vez (sem cópia mesclada).
- **G2 (fechado com limites; p5-residual `eb72999`):** o dispatch emite por
  desfecho (§3). Limites: (a) `jti_hash` só existe quando o payload do mint é
  JSON base64url legível com `jti` — payload opaco/criptografado omite o campo
  (nunca inventado); (b) a proveniência de hunt é populada por construção no
  factory real, mas não tem teste nomeado fora de Chrome (Chrome reservado ao
  `rowse_e2e`; a de imprint é provada nele); Raptor que crasha sem destroy
  mantém a entrada no mapa até o relay terminar (metadado, não persiste); (c)
  a cadeia do fill é provada em partes (resolver fake loopback, fill unit,
  dispatch com stubs, host do execute com stubs, registry/destroy em Chrome
  real) — sem um único e2e Chrome de fill porque o fixture é loopback http e
  `check_secret_target` exige frame https; (d) recusas fora do fill
  (parse/timeout do `execute`, panic) caem no fallback `InvalidRequest` ou não
  geram fact; (e) o `call_tool` público (sem header) audita sem `session_id`.
- **G3:** hash truncado de 16 hex (64 bits) é correlação, não prova — colisão
  deliberada é possível em tese; suficiente p/ audit/log, não usar como
  autenticação.
- **G4:** ids Swarm fora do charset `[A-Za-z0-9._:-]`/≤256 são omitidos pelo
  setter do audit (fail-closed; `MAX_AUDIT_ID_LEN=256` desde a p5-residual,
  alinhado a `browse_core::valid_session_id`); produtores de
  raptor/hunt/imprint seguem limitados pelos próprios validadores.
- **G5 (desenhado na p5-wiring):** quota 64/aba do registry vivo; os fills a
  recusam fail-closed antes de digitar (`try_register`). O `register()` legado
  (testes, seedings) segue best-effort e pode recusar em silêncio — quem
  depender de scrub garantido no caminho vivo deve usar `try_register`.
- **G6 (fechado na p5-wiring):** `values_text` + `forms_of` do adapter cobrem
  as formas JSON/URL no caminho vivo (provado em `vault_wiring`); valores
  não-UTF-8 seguem impossíveis no registry de texto do core (`&str`).
- **G7:** P5-08 parked (§4); P5-07 crate-level com mailbox real parked
  (`handoff`); OpenBao resolver opt-in, sem OpenBao/TLS real medido; P6-03
  intocado; Fase 5 **não** declarada fechada (§12-5 medido tecnicamente com
  ressalvas; aceite formal = operador).

## 7. Próximo passo

O que resta depende do operador ou de integração futura, não desta lane: (1)
decisão do operador sobre P5-08 (`proxyRef` fail-closed); (2) credencial real
de mailbox para o P5-07 via `handoff` + adapter TLS via `ImapTransport`; (3)
instalar o `OpenBaoSecretResolver` num ponto de wiring explícito (default segue
o painel) e fazer smoke com OpenBao real (token só via vault/`fill_secret`);
(4) wiring do OTP no `request_flare`/fill quando houver decisão de produto.
O gate final isolado da fase fica no slot do §5/orquestrador; nenhum aceite
formal é declarado aqui e a Fase 6 não inicia (P6-03 intocado).
