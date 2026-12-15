# Rowser — Imprint cifrado: persistência atômica (P2-06) e limite IndexedDB (P2-04)

> Estado: lane P2-04+P2-06 sobre `p2-imprint` @ `48805e8` (sem commit). Só
> `imprint_save`/`imprint_clone` atrás da flag `OPENCODE_BROWSER_ROWSER_TOOLS`
> (default OFF); relay vivo, perfil/Chrome do operador e OpenBao intocados.
> Código: `rust/crates/browse-relay/src/rowse.rs` (seção Imprints);
> testes: `rust/crates/browse-relay/tests/imprint_store.rs`.

## 1. O que uma captura cobre — e o que declara não cobrir

Toda captura (`capture_imprint`) carrega um campo `capture` (`CaptureInfo`),
dentro do ciphertext (snapshot) e como metadado do envelope:

```json
{
  "cookies": true,
  "localStorage": true,
  "sessionStorage": true,
  "indexDB": { "included": false, "reason": "not_implemented", "explicit_partial": true }
}
```

(`indexDB` é o nome no fio; no Rust: `indexed_db`.)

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

## 2. Envelope e cifra (inalterado no essencial)

- ChaCha20-Poly1305, nonce aleatório de 12 bytes por save, AAD
  `{imprint_id}|{origin}|1`, `sha256` hex sobre o ciphertext.
- Envelope JSON: `{version:1, imprint_id, name?, created_at, origins, entries,
  bytes, sha256, aad, ciphertext, nonce, capture}` — só ciphertext em repouso;
  plaintext só em memória entre captura/decifra e zerado após o uso nos dois
  sentidos. Campos novos de saída (`persisted`, `partial`, `capture`) são
  adições; os campos e o conjunto `required` anteriores não mudam.
- Compatibilidade: JSON antigo sem `capture` (envelope ou snapshot) desserializa
  com o default = a exclusão explícita de IndexedDB — comportamento honesto
  para envelopes pré-P2-04, sem precisar de migração.

## 3. P2-06 — Store persistente atômico 0600

### 3.1 Quando persiste (decisão de segurança)

| Situação | Comportamento |
|---|---|
| `OPENCODE_BROWSER_IMPRINT_KEY` definida (base64, 32 bytes) | Persiste em disco (`persisted:true`); sobrevive a restart do relay com a mesma chave+diretório. |
| Sem a env key (chave process-local) | **Não persiste** (`persisted:false`): o imprint vive só na memória do processo, como antes. Nenhum ciphertext órfão ilegível fica em disco. |
| Env key inválida (não decodifica p/ 32 bytes) | Erro, como já era; nada é criado em disco. |
| Store configurado mas escrita falha (IO/permissão) | `imprint_save` **falha fechado**; não vira fallback silencioso p/ memória. |

A chave nunca é gravada em disco, log ou retorno. Rotacionar/remover a env key
torna envelopes antigos ilegíveis — a decifra falha fechado (ver §5); apague o
diretório do store ao rotacionar.

### 3.2 Onde mora

- Override: `OPENCODE_BROWSER_IMPRINT_DIR` (caminho **absoluto**; relativo é recusado).
- Default: `<state>/browse/imprints` via `Paths::from_env()` — `$XDG_STATE_HOME/browse/imprints`,
  `~/.local/state/browse/imprints`, ou sob `OPENCODE_BROWSER_HOME` em relays isolados/de teste.
  Nunca o repo, nunca `/tmp` público compartilhado.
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
  `capture` inconsistente → erro. A decifra (`decrypt_snapshot`) ainda confere:
  caps, forma do AAD (`{id}|{origem}|1`), tamanho do ciphertext, sha256, tag
  AEAD (chave errada/AAD/ciphertext adulterados falham) e — ponto novo — que o
  `capture` dentro do ciphertext é **idêntico** ao do envelope; divergência
  (ex.: envelope adulterado para alegar cobertura de IDB) é recusada.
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
| `MAX_STORED_IMPRINTS` | 256 arquivos no store | `save` (conta `*.json` antes de escrever id novo) |
| Arquivo em disco | `MAX_IMPRINT_BYTES` + expansão base64 + folga (`max_imprint_file_bytes`) | `save`/`load` |

Estouro de cap é erro explícito (`ResourceExhausted` conceitual do roadmap),
sem dump de estado.

### 3.5 `imprint_id` como nome de arquivo, sem traversal

Validação por whitelist: 1–64 chars de `[A-Za-z0-9_-]`, começando alfanumérico
(`validate_imprint_id`). Sem ponto/barra: `..`, `../x`, `a/b`, `a\x`, `.hidden`,
espaços e ids longos demais são recusados em save, load e clone; o caminho
resultante ainda tem o diretório do store conferido como pai.

## 4. P2-04 — IndexedDB: o que foi medido e por que `PartialCapture`

Spike executado nesta lane num Chrome headless próprio (`launch_raptor`, perfil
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
grande. **Decisão desta lane: `PartialCapture` explícito** (acima), nunca cópia
silenciosamente parcial. Trilha para IDB completo depois: serializador tipado
com testes de restore por origem + caps (P2-04 resto) ou a cópia de perfil com
browser parado (P2-10), que cobre IDB sem entender o formato.

Nota de guarda: no driver Raptor direto esses métodos CDP não passam pelo
`GuardedTabDriver`; pelo caminho guardado do relay, `IndexedDB.*` fora de
`enable/disable` exige origem da aba (ou `OPENCODE_BROWSER_ALLOW_ALL_STORAGE=1`)
— mais um motivo para não improvisar o dump nesta lane.

## 5. Limites honestos restantes

- Sem `OPENCODE_BROWSER_IMPRINT_KEY` não há persistência (memória do processo);
  com ela, o envelope em disco só é legível com a **mesma** chave. envelopes
  sobrevivem ao restart do relay, não à rotação da chave.
- A chave vive no ambiente do processo do relay (custódia do operador); quem lê
  o ambiente lê a chave. O store não adiciona criptografia de chave-em-repouso
  além de 0700/0600 — defesa em profundidade seria age/KMS (fora desta lane).
- O cap de contagem do store é conferido antes da escrita; sob corrida de saves
  distintos ele é aproximado na margem (o rename atômico é a garantia dura).
- Symlink plantado dentro do store por quem já escreve no diretório 0700 do
  dono não é o modelo de ameaça (o diretório é do próprio usuário).
- IndexedDB (e Cache Storage/service workers) **não** são capturados nem
  restaurados; `partial:true` é o contrato. Sessões que dependem deles pedem
  P2-10 ou um futuro dump tipado — o clone atual restaura cookies/storage e
  diz exatamente isso no retorno.
- Fora de escopo, intocado: relay vivo `:19988`, browser/perfil do operador,
  `opencode.json`, OpenBao/painel, demais crates.

## 6. Testes

Equivalentes `T1 rowser-imprint store` / `T1 rowser-imprint idb` neste crate
(`rust/`, env de build do harness: `CARGO_TARGET_DIR` próprio + Chrome pinado):

```bash
cargo test -p browse-relay --test imprint_store --locked -- --test-threads=1   # 10 testes: store + PartialCapture + spike Chrome real
cargo test -p browse-relay --test rowse_tools  --locked -- --test-threads=1   # regressão (fakes, sem Chrome)
cargo test -p browse-relay --test rowse_e2e    --locked -- --test-threads=1   # Chrome real: save/clone declaram partial; clone restaura cookies/storage
cargo clippy -p browse-relay --all-targets --locked -- -D warnings
```

Cobertos em `imprint_store`: roundtrip + reload por nova instância do store com
a mesma chave de teste; 0600/0700 conferidos; varredura canário no diretório =
0 (valores e a chave); chave errada; adulteração de ciphertext/sha256/AAD/id/
capture e JSON truncado/arquivo oversize (tudo fail-closed); caps de bytes,
entries e contagem sem criar arquivo; traversal de id sem escrever fora do
store; falha atômica simulada (rename sobre diretório) sem temp residual;
concorrência (ids distintos e mesmo id); decisão de persistência e resolução
de diretório (override absoluto, relativo recusado, default `imprints`);
marcador `PartialCapture` (wire, inconsistências recusadas, divergência
envelope↔ciphertext recusada, JSON antigo sem `capture`); e o probe IDB em
Chrome real (metadados CDP/JS OK, dump ingênuo perde `Blob`/`ArrayBuffer`).
