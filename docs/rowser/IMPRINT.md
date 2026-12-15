# Rowser — Imprint cifrado: crate `rowser-imprint`, relay (P2-02/03/06/07/08) e limite IndexedDB (P2-04)

> Estado: lane p2-relay-core sobre `rowser-integration` @ `bb495ee` (crate `rowser-imprint`
> mergeado da lane p2-crate; sem commit). Só `imprint_save`/`imprint_clone` atrás da flag
> `OPENCODE_BROWSER_ROWSER_TOOLS` (default OFF); relay vivo `:19988`, perfil/Chrome do operador e
> OpenBao intocados. Código: `rust/crates/rowser-imprint/` (núcleo puro) e
> `rust/crates/browse-relay/src/rowse.rs` §Imprints (driver + tools). Testes:
> `rust/crates/browse-relay/tests/imprint_*.rs`, `rowse_tools.rs`, `rowse_e2e.rs`,
> `rust/crates/browse/tests/mcp_protocol.rs`.

## 0. Onde mora cada metade (extração P2)

| Metade | Crate | Conteúdo |
|---|---|---|
| Pura (schema, caps, CHIPS, escopo, cifra, store) | `rowser-imprint` | `ImprintEnvelope`/`ImprintSnapshot` (+`validate`), `CaptureInfo`/`IndexedDbCapture`/`PartialCapture`, `normalize_cookies`/`drop_expired_cookies`, `parse_storage_result`/`storage_restore_expression`/`validate_storage_scope*`/`validate_storage_caps*`, `encrypt_imprint*`/`decrypt_imprint`/`decrypt_snapshot`, `ImprintFileStore`, decisão de persistência, `origin_of`/`host_of_origin`/`cookie_matches_origin` |
| Driver/tools | `browse-relay` (`rowse.rs`) | `capture_imprint`, `set_imprint_cookies`, `restore_imprint_storage`, `restore_imprint`, `wait_ready`, `aad_origin`, tools `imprint_save`/`imprint_clone`, cache em memória `IMPRINTS` |

`rowse.rs` reexporta a API do crate (`rowse::ImprintEnvelope`, `encrypt_imprint`,
`origin_of`, ...); não sobrou cópia local. `browse-relay` depende de
`rowser-imprint` por path e não usa mais `chacha20poly1305` diretamente
(`rust/Cargo.lock`: só a lista de deps do pacote mudou).

## 1. O que uma captura cobre — e o que declara não cobrir

Toda captura (`capture_imprint`) carrega um campo `capture` (`CaptureInfo`),
dentro do ciphertext (snapshot) e como metadado do envelope:

```json
{
  "cookies": true,
  "localStorage": true,
  "sessionStorage": true,
  "indexedDB": { "included": false, "reason": "not_implemented", "explicit_partial": true }
}
```

(`indexedDB` é o nome no fio; no Rust: `indexed_db`.)

- `imprint_save` retorna sempre `partial: true` + o `capture` completo quando a
  captura é parcial, e `imprint_clone` repete `partial`/`capture` no retorno.
  Nunca existe captura silenciosamente parcial: cobertura inconsistente
  (`included && explicit_partial`, ou excluído sem a flag) é recusada em
  `CaptureInfo::validate`, na cifra, na leitura do store e na decifra.
- O clone restaura cookies + local/sessionStorage e **nunca** finge restaurar
  IndexedDB: quem consome o retorno vê `partial:true` e pode decidir não
  depender de sessão que viva só em IDB.
- Outros armazenamentos fora da captura (Cache Storage, service workers)
  também não entram; o sinal público dessa incompletude é o mesmo
  `partial:true`, com o campo `indexedDB` registrando o motivo medido (§4).

## 2. Envelope e cifra

- ChaCha20-Poly1305, nonce aleatório de 12 bytes por save, AAD
  `{imprint_id}|{origin}|1`, `sha256` hex sobre o ciphertext.
- Envelope JSON: `{version:1, imprint_id, name?, created_at, origins, entries,
  bytes, sha256, aad, ciphertext, nonce, capture}` — só ciphertext em repouso;
  plaintext só em memória entre captura/decifra e zerado após o uso nos dois
  sentidos (`decrypt_snapshot` faz `fill(0)` em sucesso e falha). Campos novos
  de saída (`persisted`, `partial`, `capture`) são adições; os campos e o
  conjunto `required` anteriores não mudam.
- Compatibilidade: JSON antigo sem `capture` (envelope ou snapshot) desserializa
  com o default = a exclusão explícita de IndexedDB — comportamento honesto
  para envelopes pré-P2-04, sem precisar de migração.
- `encrypt_*` valida `imprint_id` (whitelist) e origem não-vazia antes do
  cipher; `decrypt_imprint` valida o envelope inteiro (caps, forma do AAD,
  sha256, nonce) antes de abrir o AEAD.

## 3. P2-06 — Store persistente atômico 0600

### 3.1 Quando persiste (decisão de segurança)

| Situação | Comportamento |
|---|---|
| `OPENCODE_BROWSER_IMPRINT_KEY` definida (base64, 32 bytes) | Persiste em disco (`persisted:true`); sobrevive a restart do relay com a mesma chave+diretório. |
| Sem a env key (chave process-local) | **Não persiste** (`persisted:false`): o imprint vive só na memória do processo. Nenhum ciphertext órfão ilegível fica em disco. |
| Env key inválida (não decodifica p/ 32 bytes) | Erro, como já era; nada é criado em disco. |
| Store configurado mas escrita falha (IO/permissão) | `imprint_save` **falha fechado**; não vira fallback silencioso p/ memória. |

**Janela sem-key (decisão explícita, P2-06):** sem `OPENCODE_BROWSER_IMPRINT_KEY`
o imprint é memória pura (`persisted:false`): um restart do relay perde todos os
imprints e quem os guardou só na memória recebe "no imprint ..." no clone
seguinte. Essa janela é **aceita e declarada** (é o custo de nunca gravar
ciphertext com chave efêmera), não um bug. Deploy de produção exige chave
estável (custódia do operador) **e** `OPENCODE_BROWSER_IMPRINT_DIR` ou um state
dir estável; sem isso o produto não promete imprints entre restarts.

A chave nunca é gravada em disco, log ou retorno. Rotacionar/remover a env key
torna envelopes antigos ilegíveis — a decifra falha fechado (§5); apague o
diretório do store ao rotacionar.

### 3.2 Onde mora

- Override: `OPENCODE_BROWSER_IMPRINT_DIR` (caminho **absoluto**; relativo é recusado).
- Default: `<state>/browse/imprints` (`$XDG_STATE_HOME/browse/imprints`,
  `~/.local/state/browse/imprints`, ou sob `OPENCODE_BROWSER_HOME` em relays
  isolados/de teste) — o mesmo layout de `Paths::from_env`, espelhado no crate
  sem depender de `browse-relay`. Nunca o repo, nunca `/tmp` público compartilhado.
- Um arquivo por imprint: `<imprint_id>.json`. O diretório do store é criado/forçado
  0700; antecessores (ex.: o state dir) são responsabilidade do layout normal do relay.

### 3.3 Escrita e leitura

- Escrita atômica via `browse_core::files::write_private`: temp 0600 com
  `create_new` → escrita → `fsync` do arquivo → `rename` → `fsync` do pai;
  em erro, o temp é removido (nenhum `.partial-*` sobra). Após o rename o
  arquivo recebe `chmod 0600` explícito (Unix). Concorrência: saves distintos
  não se interferem; dois saves do mesmo id deixam **um** envelope inteiro
  (o último rename vence), nunca bytes intercalados.
- Só ciphertext + sha256 + metadados vão ao disco (incl. o rótulo `name`, que é
  metadado não secreto, e o `capture`). Varredura de bytes/strings-sentinela de
  teste no diretório inteiro = 0 hits de plaintext (provado em teste).
- Leitura fail-closed (`ImprintFileStore::load`): arquivo ausente → `None`;
  JSON inválido, tamanho acima do teto, `imprint_id` ≠ nome do arquivo
  (envelope trocado), sha256 divergente, nonce ≠ 12 bytes, versão ≠ 1 ou
  `capture` inconsistente → erro. A decifra (`decrypt_snapshot`) ainda confere
  o envelope inteiro e que o `capture` dentro do ciphertext é **idêntico** ao do
  envelope; divergência (ex.: envelope adulterado para alegar cobertura de IDB)
  é recusada.
- Lookup do clone: cache em memória primeiro; em falta, o store em disco
  (quando configurado). Envelope presente-mas-corrompido no disco é erro,
  nunca vira "não encontrado".
- Erros nunca carregam valores: só `imprint_id` (devolvido ao chamador no save)
  e contagens/tamanhos.

### 3.4 Caps (antes de gravar e antes de ler/decifrar)

| Cap | Valor | Onde barra |
|---|---|---|
| `MAX_IMPRINT_BYTES` | 8 MiB (plaintext e ciphertext) | captura serializada, `encrypt_*`, `save`, `load`, `decrypt` |
| `MAX_IMPRINT_ENTRIES` | 10 000 (cookies + pares storage) | `capture_imprint`, `encrypt_*`, `save`, `load`, `decrypt` |
| `MAX_STORAGE_BYTES` | 2 MiB (payload `{local,session}` serializado) | `capture_imprint`, `storage_restore_expression` |
| `MAX_STORED_IMPRINTS` | 256 arquivos no store | `save` (conta `*.json` antes de escrever id novo) |
| Arquivo em disco | `MAX_IMPRINT_BYTES` + expansão base64 + folga (`max_imprint_file_bytes`) | `save`/`load` |

Estouro de cap é erro explícito com prefixo estável `ResourceExhausted:` e as
substrings históricas `MAX_IMPRINT_BYTES`/`MAX_IMPRINT_ENTRIES` (ou
`MAX_STORAGE_BYTES`), sem dump de estado/valores e sem truncar. As tools
propagam esse erro como resultado `isError:true` (§5.4).

### 3.5 `imprint_id` como nome de arquivo, sem traversal

Validação por whitelist: 1–64 chars de `[A-Za-z0-9_-]`, começando alfanumérico
(`validate_imprint_id`). Sem ponto/barra: `..`, `../x`, `a/b`, `a\x`, `.hidden`,
espaços e ids longos demais são recusados em save, load e clone; o caminho
resultante ainda tem o diretório do store conferido como pai.

## 4. P2-04 — IndexedDB: o que foi medido e por que `PartialCapture`

Spike executado num Chrome headless próprio (`launch_raptor`, perfil
descartável, fixture loopback) com uma base `probe-db` (store `kv`, keyPath
`id`) contendo valores simples **e** estruturados (objeto aninhado, `Date`,
`ArrayBuffer`/typed array, `Blob`). Método e tempos são medianas de probe
único — o teste permanente (`idb_spike_real_chrome_...`) não trava nestes
números:

| Caminho | Medido | Conclusão |
|---|---|---|
| CDP `IndexedDB.enable` | OK (`{}`), ~1–3 ms | Domínio abre; exige `enable` na sessão. |
| CDP `requestDatabaseNames {securityOrigin}` | OK, lista a base, ~1–2 ms; sem origem/storageKey/bucket → erro de protocolo nomeando as três formas | Metadados enumeráveis. |
| CDP `requestDatabase {securityOrigin, databaseName}` | OK, retorna stores com `keyPath` tipado, `autoIncrement` e índices, ~1–3 ms | Schema recuperável. |
| CDP `requestData` | **`Invalid parameters` em todas as formas tentadas** (~0–6 ms): sem `keyRange`, `keyRange:null`, `{}`, `lower` como string e como `{string}`, com `skipCount/pageSize`, com `storageKey`, e em snake_case | O caminho de dados do CDP não devolveu entradas no Chrome pinado; depender dele seria chute de protocolo. |
| JS `indexedDB.databases()` (via `Runtime.evaluate`, awaitPromise) | OK, lista `{name, version}` | Enumeração por JS funciona no isolated/main world. |
| JS dump ingênuo `JSON.stringify(getAll())` | Perde tipos **em silêncio**: `Blob` → `{}`, `ArrayBuffer` → `{}`, `Date` → string ISO | Dump ingênuo é perda disfarçada de sucesso. |
| JS dump com serializador custom | Recupera `Date`/`ArrayBuffer` marcando tipos; `Blob` exige `await blob.arrayBuffer()` por registro e tratamento de `File`/streams | Dump fiel é um serializador tipado novo, com caps próprios. |

Um dump completo fiel ainda precisaria: recriar bases com versão, stores
(keyPath/autoIncrement), índices (únicos/multiEntry), chaves compostas/array,
contador de autoIncrement, ordem de cursor, paginação com teto (um `getAll`
sem teto é um OOM esperando acontecer), escopo multi-origem/frame, e o restore
simétrico — esforço L do roadmap, com superfície de corrupção silenciosa
grande. **Decisão: `PartialCapture` explícito** (acima), nunca cópia
silenciosamente parcial. Trilha para IDB completo depois: serializador tipado
com testes de restore por origem + caps (P2-04 resto) ou a cópia de perfil com
browser parado (P2-10), que cobre IDB sem entender o formato.

Nota de guarda: no driver Raptor direto esses métodos CDP não passam pelo
`GuardedTabDriver`; pelo caminho guardado do relay, `IndexedDB.*` fora de
`enable/disable` exige origem da aba (ou `OPENCODE_BROWSER_ALLOW_ALL_STORAGE=1`)
— mais um motivo para não improvisar o dump.

## 5. P2-02/P2-03/P2-07/P2-08 — relay: CHIPS, isolated world, escopo, caps, clone

### 5.1 Captura (`capture_imprint`)

- **Cookies** pelo normalizador do crate: `partitionKey` (`topLevelSite`,
  `hasCrossSiteAncestor`), `sourceScheme`, `sourcePort`, `sourceType`,
  `sameParty`, `priority`, `sameSite`, `httpOnly`, `secure` e `expires` são
  preservados; cookie com `expires > 0 && expires <= now` é descartado;
  sessão/`-1`/`0` ficam. Filtro `origins` mantém host-suffix match (como antes).
- **Storage no isolated world**: `TabDriver::evaluate` com
  `Realm { frame: main.id, world: World::Isolated }` (main frame de
  `driver.frames()`). Página que sobrescreve `Object.entries`, o global
  `localStorage` ou `Storage.prototype` na main world não vê nem altera a captura.
- **Escopo**: com `origins` não vazio, a origem do main frame precisa estar no
  filtro (match exato de origem após `origin_of`) **antes** de ler storage;
  senão erro (sem captura parcial silenciosa).
- **Caps**: `MAX_STORAGE_BYTES` no payload de storage e `MAX_IMPRINT_ENTRIES`
  no total de entradas, ambos fail-closed sem truncar.

### 5.2 Restore (`set_imprint_cookies`/`restore_imprint_storage`)

- Cookies expirados no momento do restore são descartados antes do
  `Storage.setCookies` (um snapshot pode sobreviver ao cookie); CHIPS passa intacto.
- Storage só restaura se a origem atual da aba estiver entre as origens salvas
  (`validate_storage_scope`); a expressão do crate é JSON-injetada, escapada
  (`<>&`, U+2028/29) e capada. Executa no isolated world do main frame.

### 5.3 Clone (`imprint_clone`)

Ordem: decifra → valida caps de storage → resolve alvo → **valida escopo do alvo
antes de spawnar** (com storage não-vazio; alvo de outra origem é recusado sem
abrir Raptor) → spawn → `Storage.setCookies` antes de navegar → navigate →
`wait_ready` (10 s) → restaura storage na origem salva → verificação best-effort
de cookies. Falha em qualquer passo desconecta/limpa os Raptors já abertos.
A fonte é imutável: capturar/clonar só lê o envelope/snapshot.

### 5.4 Tools (P2-08)

- `imprint_save`/`imprint_clone` declaram `outputSchema`; a saída real é
  validada contra ele no E2E (`schema_mismatch == None`) e os schemas são
  conferidos no `mcp_protocol` (mantendo as contagens 35/36/46/47).
- Caps retornam erro com prefixo `ResourceExhausted:` e a substring do cap,
  como resultado `isError:true` (sem panic, sem dump de estado).

## 6. Evidência medida (lane p2-relay-core)

Ambiente: `CARGO_TARGET_DIR=/tmp/opencode/target-p2`, `CARGO_BUILD_JOBS=2`,
Chrome `/tmp/opencode/chrome/chrome-linux64/chrome`. Crate `rowser-imprint`:
36 testes (report da lane p2-crate, merge `ad8a562`).

| Gate | Comando | Resultado |
|---|---|---|
| crate + store + IDB | `cargo test -p browse-relay --test imprint_store --locked -- --test-threads=1` | 10 passed, 0 failed |
| hardening novo | `cargo test -p browse-relay --test imprint_clone_hardening --locked -- --test-threads=1` | 5 passed, 0 failed |
| Chrome real novo | `cargo test -p browse-relay --test imprint_capture_e2e --locked -- --test-threads=1` | 2 passed, 0 failed |
| tools fake | `cargo test -p browse-relay --test rowse_tools --locked -- --test-threads=1` | 20 passed, 0 failed |
| E2E relay+Chrome | `cargo test -p browse-relay --test rowse_e2e --locked -- --test-threads=1` | 1 passed, 0 failed |
| MCP | `cargo test -p rowser --test mcp_protocol --locked -- --test-threads=1` | 10 passed, 0 failed |
| lib do relay | `cargo test -p browse-relay --lib --locked` | 218 passed, 0 failed, 1 ignored |
| clippy | `cargo clippy -p browse-relay -p rowser --all-targets --locked -- -D warnings` | ok |
| fmt | `cargo fmt --all -- --check` | ok |

Medições de comportamento:

- **CHIPS (Chrome real, loopback http):** `Storage.setCookies` aceitou cookie
  particionado (`secure:true`, `sameSite:"None"`, `partitionKey.topLevelSite`
  = origem, `sourcePort` da fixture). A captura preservou
  `partitionKey {topLevelSite:"http://127.0.0.1", hasCrossSiteAncestor:false}`,
  `sourceScheme:"Secure"`, `sourcePort`, `expires`; o restore numa segunda aba
  devolveu o cookie com o mesmo `partitionKey`/`sourceScheme`/`sourcePort`.
  (Chrome normaliza `topLevelSite` para o site sem porta.)
- **Isolated world (Chrome real):** página que na main world sobrescreve
  `Object.entries` (throw), o global `localStorage` (objeto falso) e
  `Storage.prototype.setItem` (throw) → `capture_imprint` leu os valores reais
  (`k=real`, `s=real-session`), `restore_imprint_storage` gravou os pares e uma
  re-captura os leu de volta; restore com origem estrangeira recusado.
- **Clone E2E (relay + Chrome):** 2 Raptors clonados restauram cookie +
  localStorage + sessionStorage; mutar o clone A não afeta o clone B nem a
  fonte; a fonte mantém os valores originais; alvo de outra origem recusado
  sem spawnar Raptor; valor de 2 MiB+1 em localStorage → `imprint_save` falha
  `ResourceExhausted ... MAX_STORAGE_BYTES`.
- **Cap no tool (clone):** envelope forjado em disco com 10 001 entries →
  `imprint_clone` falha `ResourceExhausted ... MAX_IMPRINT_ENTRIES` antes de
  abrir qualquer Raptor (teste re-executa o binário em child process com a env
  key, porque edition 2024 não tem `set_var` seguro).
- **Plaintext no disco:** varredura canário no diretório inteiro do store = 0
  hits (teste do crate/`imprint_store`).

## 7. Limites honestos restantes

- IndexedDB (e Cache Storage/service workers) **não** são capturados nem
  restaurados; `partial:true` é o contrato. Sessões que dependem deles pedem
  P2-10 ou um futuro dump tipado.
- Só o main frame: storage de iframes não entra na captura.
- Filtro `origins` precisa incluir a origem exata da aba: filtro só de host é
  recusado antes da leitura de storage (mensagem diz para passar a origem completa).
- Restore de storage exige a origem exata salva; `imprint_clone` com `url`
  explícita de outra origem é recusado quando há storage (sem spawn).
- CHIPS foi provado em loopback http com Chrome real; cookies particionados em
  produção (HTTPS/`SameSite=None; Secure; Partitioned`) não foram medidos aqui.
  `partitionKey` malformado (sem tipos esperados) é omitido pela normalização do
  crate e o cookie fica sem partição (CDP confiável emite tipos corretos).
- `wait_ready` ainda usa `Runtime.evaluate` na main world para
  `document.readyState` (só prontidão, nenhum valor de sessão). A verificação
  pós-clone é best-effort: lê cookies e não compara valores.
- Sem `OPENCODE_BROWSER_IMPRINT_KEY` não há persistência (janela aceita, §3.1);
  com ela, o envelope em disco só é legível com a **mesma** chave. A chave vive
  no ambiente do relay (custódia do operador): quem lê o ambiente lê a chave; o
  store não adiciona criptografia de chave-em-repouso além de 0700/0600.
- O cap de contagem do store é conferido antes da escrita; sob corrida de saves
  distintos ele é aproximado na margem (o rename atômico é a garantia dura).
- Symlink plantado dentro do store por quem já escreve no diretório 0700 do
  dono não é o modelo de ameaça (o diretório é do próprio usuário).
- Cookie de sessão (sem `expires`/`-1`) é restaurado sem expiração; quotas e
  regras de domínio do Chrome podem ainda recusar um cookie no restore, e aí o
  erro de `Storage.setCookies` aparece ao chamador.

## 8. Próximo passo

- Rodada futura de stress/produto: soak de 100 clones com RSS/fds (lane
  p2-soak), cópia de perfil com browser parado (P2-10) para cobrir IDB/serviços,
  dump tipado de IDB com caps, CHIPS em HTTPS real e restore multi-origem.
- Antes de release: decidir a custódia da chave de produção (chave estável +
  state dir) e documentar a janela de memória para o usuário final.
