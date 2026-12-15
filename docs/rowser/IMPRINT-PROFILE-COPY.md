# Rowser — P2-10: cópia de perfil parado (`profile_copy`)

> Estado: lane `p2-profile-copy` sobre `rowser-integration` @ `bb495ee`
> (crate `rowser-imprint` já mergeado). Sem relay vivo `:19988`, sem
> browser/perfil do operador, sem commit/push/deploy. Chrome usado apenas
> headless próprio (`--headless=new --dump-dom`) em diretórios temporários.
> Síntese da lane: `p2-profile-copy-report.md` (handoff). Contrato irmão:
> [`IMPRINT.md`](IMPRINT.md) (envelope cifrado, `PartialCapture`).

## 1. Decisão: quando usar (e quando não usar)

O caminho padrão continua sendo o imprint cifrado (`imprint_save` /
`imprint_clone`): cookies + local/sessionStorage, com `partial: true`
declarado porque IndexedDB, Cache Storage e service workers **não** entram
na captura explícita (`docs/rowser/IMPRINT.md` §1, §4).

A cópia de perfil é o **fallback explícito** para o caso em que o chamador
vê `partial: true` **e** a sessão depende de IndexedDB/Cache/SW. Nesse caso,
copia-se o `user-data-dir` inteiro com o browser **parado** e restaura-se
relançando um processo Chrome novo sobre a cópia — sem entender o formato
de nenhum dos bancos. Consequências da decisão:

- Não é default, não é automático: nada no relay chama isto ainda (wiring
  é de lane posterior; §7). Quem decide é o chamador, vendo `partial:true`.
- Cobre por construção o que a cópia física do diretório contém: LevelDB de
  IndexedDB/localStorage, Cache Storage, service workers, cookies do disco,
  journal/WAL como estiverem em repouso.
- O preço é um snapshot de filesystem, não uma captura de sessão: ver §5
  (limites) antes de depender disto em produção.

## 2. API (`rust/crates/rowser-imprint/src/profile_copy.rs`)

| Item | Onde | Notas |
|---|---|---|
| `copy_profile_dir(src, dst)` | `profile_copy.rs:94` | Cap default `DEFAULT_MAX_PROFILE_BYTES` |
| `copy_profile_dir_limited(src, dst, Option<u64>)` | `profile_copy.rs:101` | `None` = sem teto (streaming protege a memória, não o disco) |
| `ProfileCopyReport { files, directories, bytes }` | `profile_copy.rs:62` | Só contagens; `directories` inclui a raiz; `bytes` = payload de arquivo |
| `profile_has_lock(src)` | `profile_copy.rs:78` | Lock na raiz do perfil (`symlink_metadata`: symlink dangling conta) |
| `PROFILE_LOCK_NAMES` | `profile_copy.rs:46` | `SingletonLock`/`SingletonSocket`/`SingletonCookie` |
| `DEFAULT_MAX_PROFILE_BYTES` (2 GiB) | `profile_copy.rs:52` | Ver §3.5 |

Reexport em `rowser_imprint::…` (`src/lib.rs:31,42`). Nenhuma dependência
nova: só `std` + `anyhow` + `browse_core::rand::random_hex` (já no crate).

## 3. Contrato fail-closed

1. **Fonte**: diretório existente; raiz symlink é recusada
   (`validate_source`, `profile_copy.rs:148`). Um symlink qualquer na árvore
   (arquivo ou diretório) recusa a cópia inteira — nada no destino pode
   apontar para fora dele (`copy_contents`, `:200`). Arquivo não-regular
   (FIFO/socket/device) também recusa (`:225`).
2. **Lock de Chrome parado na raiz** (`profile_has_lock`, `:78`): presença de
   qualquer `Singleton*` na raiz recusa **antes** de copiar. Lock mais
   profundo aborta a caminhada no meio (temp removido, destino nunca
   criado). Há rechecagem do lock imediatamente antes do rename (`:131`).
   Detalhes e fraquezas da heurística: §5.2.
3. **Destino**: não pode existir (nunca sobrescrito, `:163`), o pai precisa
   existir (não criamos pais silenciosamente, `:168`; pai symlink recusado),
   e fonte/destino não podem se sobrepor no espaço canônico (`:177-182` —
   destino dentro da fonte é a recursão óbvia).
4. **Atomicidade**: cópia para sibling temporário aleatório
   `<dst>.partial-<rand>` reivindicado com criação exclusiva (`:109-120`),
   0700 em diretórios e 0600 em arquivos (Unix; modo criado já restrito e
   reforçado com chmod — arquivo solto 0644 na fonte vira 0600 no destino).
   Streaming em buffer de 64 KiB (`copy_file`, `:233`), `fsync` por arquivo,
   `fsync` por diretório ao fechar seus filhos (`sync_dir`, `:277`), rename
   para o destino e `fsync` do pai. Qualquer erro remove a árvore temp
   (`:141-143`): o destino é **completo ou ausente**, nunca parcial — e um
   destino pré-existente sai intacto (medido em teste).
5. **Teto de tamanho**: o cap é conferido **durante** o streaming
   (`:257-261`, prefixo `ResourceExhausted:` como no resto do crate). O
   default é 2 GiB — deliberadamente longe do cap de 8 MiB do envelope
   imprint, que não faz sentido para perfil (cache/LevelDB). Perfil novo
   headless medido aqui: ~1,5–2,4 MB (§4); perfil real com cache é ordens
   maior, daí o teto configurável. `None` desliga o teto mas o streaming
   mantém a memória plana; o `ProfileCopyReport.bytes` sempre devolve o
   tamanho medido para o chamador decidir.
6. **Sem vazamento em erro/log**: erros são genéricos (sem nome de arquivo
   do perfil, sem valores); o retorno carrega apenas contagens e total de
   bytes. O módulo nunca interpreta conteúdo (copia bytes opacos).
7. **Segredos**: o diretório copiado contém segredos de sessão (bancos de
   cookies/storage cifrados em repouso pelo material do Chrome/OS — a
   própria cópia inclui esse material, §5.5). Fica 0700/0600, deve morar
   **fora de qualquer repo** e ser tratado como credencial: nunca logar,
   nunca commitar, apagar ao descartar a sessão.

## 4. Medições (evidência desta lane)

Ambiente: worktree `/tmp/opencode/p2-profile-copy` @ `bb495ee`,
`CARGO_TARGET_DIR=/tmp/opencode/target-p2-profile`, `CARGO_BUILD_JOBS=2`,
Chrome `/tmp/opencode/chrome/chrome-linux64/chrome` via
`BROWSE_TEST_CHROME` (headless próprio, perfil temporário).

| Medição | Resultado |
|---|---|
| `cargo test -p rowser-imprint --test profile_copy --locked -- --test-threads=1` | **9 passed, 0 failed** (~0,9 s) |
| `cargo test -p rowser-imprint --locked -- --test-threads=1` | **45 passed, 0 failed** (36 anteriores + 9 novos; unit 0, doc 0) |
| `cargo clippy -p rowser-imprint --all-targets --locked -- -D warnings` | limpo (após 2 fixes de teste: const-assert, `vec!` inútil) |
| `cargo fmt --all -- --check` | limpo |
| Roundtrip Chrome real — run 1 | cópia: **138 arquivos, 76 dirs, 2.403.216 bytes**; relançado na cópia, cookie e localStorage presentes no DOM |
| Roundtrip Chrome real — run 2 | cópia: **137 arquivos, 76 dirs, 1.492.532 bytes**; idem assert verde |
| `BROWSE_TEST_CHROME` definido p/ binário ausente | teste **falha** (`Chrome env … points at a missing binary`) — env definido nunca vira skip silencioso |

O detalhe do teste Chrome (`tests/profile_copy.rs:410`): fixture HTTP em
loopback (`127.0.0.1:0`, thread própria com parada limpa) serve `/set` com
`Set-Cookie: pc=…; Max-Age=3600` e script que grava `localStorage`; Chrome
headless semeia o perfil e sai; o teste confirma ausência de lock
(`profile_has_lock == false` — saída limpa remove o `SingletonLock`), copia,
relança na cópia e lê `document.cookie` + `localStorage.getItem` refletidos
no DOM via `/get`. Timeout limitado (60 s/lançamento), filho morto em Drop,
perfis/servidor removidos em Drop. Sem `--virtual-time-budget`: não foi
preciso flush assistido — a saída limpa do processo bastou nas duas runs.

Matriz FS (todos com assert de “nada sobrou”: sem destino e sem
`.partial-*` ao lado): árvore com subdirs/arquivo de 300 KB (conteúdo e
modos conferidos byte a byte), destino existente preservado, lock na raiz
(os 3 nomes; `SingletonLock` como symlink dangling, que é o formato real),
lock aninhado, symlink p/ arquivo, symlink p/ diretório (escape), FIFO,
fonte ausente/fonte arquivo/destino dentro da fonte/pai ausente, cap
estourando no meio (temp removido) e cap `None` copiando, perfil vazio.

## 5. Limitações, gaps e riscos (honestos)

### 5.1 Snapshot parado não é migração viva nem cópia atômica da fonte
A atomicidade garantida é do **destino** (completo ou ausente). Em relação à
fonte, é um snapshot sequencial: se algo escrever na fonte durante a cópia,
o resultado pode misturar estados de instantes diferentes (ex.: LevelDB
inconsistente entre `.log` e `.ldb`). A premissa “browser parado” é do
chamador — o código só a verifica heuristicamente (§5.2). Não há snapshot
de filesystem (LVM/btrfs/ZFS) nem pausa de escrita.

### 5.2 Lock check é heurística, nas duas direções
- **Falso negativo (o perigoso)**: lock removido mas browser ainda vivo
  escrevendo (shutdown em andamento), ou browser que **inicia durante** a
  cópia. Mitigações presentes: lock aninhado aborta a caminhada, rechecagem
  imediatamente antes do rename (`profile_copy.rs:131`), e em Unix o
  arquivo aberto é conferido por `(dev, ino)` contra o `lstat`
  (`:234-241`) — troca de inode no meio é recusada. Resíduo honesto:
  existe uma janela TOCTOU entre a rechecagem e o `rename`; um destino
  **criado nessa janela** como diretório vazio pelo mesmo usuário poderia
  ser substituído pelo rename (rename sobre diretório vazio tem sucesso
  no Unix). Não usamos `renameat2(RENAME_NOREPLACE)` porque exigiria dep
  nova (`libc` não é dependência do crate). Modelo de ameaça aceito:
  diretório do próprio usuário, sem escritor concorrente hostil.
- **Falso positivo (o chato)**: crash do Chrome deixa `SingletonLock`
  órfão e a cópia é recusada até alguém limpar o perfil. Comportamento
  desejado (fail-closed); quem chama precisa de caminho de limpeza manual
  consciente — apagar lock de perfil de browser vivo corrompe a sessão.
- Lock presente mas browser morto há muito = recusa. Lock ausente ≠ prova
  de browser parado (§5.1).

### 5.3 Journal/WAL e estado “tombado”
Copiamos bytes como estão. Com o browser encerrado limpiamente, LevelDB já
fez checkpoint no shutdown. Com perfil de engine **morta por crash**
(journal/WAL não aplicados), a cópia é fiel e a recuperação é a do próprio
Chrome ao relançar sobre a cópia — não medida nesta lane (só saída limpa
foi medida). Transação só presente em WAL de processo morto pode ou não
sobreviver conforme a recuperação do Chrome; não prometer o contrário.

### 5.4 Portabilidade
- Modos 0700/0600 só são aplicados em Unix. Fora de Unix os arquivos nascem
  com os defaults da plataforma (sem chmod) — em Windows
  `File::open(dir).sync_all()` tende a falhar e a cópia recusa tudo:
  **não testado em Windows/macOS**; esta lane mediu Linux/Chrome pinado.
- `fsync` de diretório propaga erro (fail-closed): filesystems exóticos
  onde sync de dir falha tornam a cópia impossível em vez de silenciosamente
  não-durável. Em fs local comum (tmpfs/ext4 medido) funciona.
- **Outra máquina/usuário**: não medido. A cópia inclui o material de
  cofres do Chrome (`Local State` etc.); se esse material é amarrado a
  keyring do SO/usuário, cookies/storage podem não decifrar em outro
  contexto. Medido apenas: mesmo host, mesmo usuário, processo novo.
- Symlinks legítimos em perfil real envelhecido recusam a cópia inteira
  (seguro, mas pode surpreender). Medido: perfil novo pós-saída-limpa não
  contém symlink além do lock já removido. Perfil do operador **não** foi
  tocado por escopo — a taxa de recusa em perfis reais é desconhecida.
- Hardlinks na fonte viram arquivos independentes no destino (conteúdo
  copiado de novo): seguro (nenhum link para fora é preservado), mas o
  `bytes` do report conta duplicado e o disco destino pode crescer além
  do tamanho aparente da fonte.

### 5.5 Segredos e ciclo de vida do destino
O destino é, ele mesmo, uma credencial de sessão completa (mais ampla que
um imprint: inclui tudo que o Chrome guardou). 0700/0600 mitigam leitura
por terceiros no mesmo host, mas: quem lê o destino lê a sessão. Nada aqui
periodiza/apaga destinos — o chamador é dono do ciclo de vida (criar fora
do repo, apagar ao fim, não logar caminhos de conteúdo). Rotação de
segredo do site (revogar sessão) continua sendo a invalidação real.

### 5.6 Outros limites deliberados
- Profundidade máxima de aninhamento 128 (`profile_copy.rs:55`): acima
  disso a cópia recusa (proteção contra árvore patológica, não limite real
  de perfil).
- Cap conta **bytes de payload copiados**, não blocos de disco; cap `None`
  não protege contra disco cheio (só streaming protege a memória).
- Erros genéricos sem nome de arquivo dificultam debug operacional —
  trade-off deliberado anti-vazamento (§3.6). Debug local: reproduzir com
  a árvore de teste, não com o perfil real.
- O relay **não** consome o módulo ainda: nenhum tool novo, nenhuma flag.
  `PartialCapture` continua sendo o contrato público até a lane de wiring
  decidir a superfície (tool dedicada × parâmetro explícito).

## 6. Testes

```bash
export CARGO_TARGET_DIR=/tmp/opencode/target-p2-profile CARGO_BUILD_JOBS=2
export BROWSE_TEST_CHROME=/tmp/opencode/chrome/chrome-linux64/chrome
cargo test -p rowser-imprint --test profile_copy --locked -- --test-threads=1 --nocapture
cargo test -p rowser-imprint --locked -- --test-threads=1
cargo clippy -p rowser-imprint --all-targets --locked -- -D warnings
cargo fmt --all -- --check
```

Cobertura (`tests/profile_copy.rs`): cópia de árvore/modos/report (`:67`),
destino existente (`:110`), locks raiz+aninhado (`:125`), symlink
arquivo/dir (`:165`), arquivo especial/FIFO (`:193`), fontes inválidas e
overlap (`:208`), cap atômico + `None` (`:237`), perfil vazio (`:258`),
roundtrip Chrome real (`:410`). O teste Chrome pula **só** se nenhum
Chrome existir (envs `BROWSE_TEST_CHROME`/`OPENCODE_BROWSER_CHROME` ou o
caminho pinado conhecido); com env definido e binário ausente ele **falha**
(medido, §4) — o ramo “nenhum Chrome instalado” é o único não exercitado
nesta máquina (o pinado está presente).

## 7. Próximo passo

1. Lane de wiring no relay (p2-relay-core/final): decidir a superfície —
   provavelmente tool/flag explícita separada de `imprint_clone`, que só
   pode ser invocada com o browser da sessão **parado** (o tool layer
   precisa parar/confirmar a sessão antes; este módulo não sabe parar o
   browser de ninguém).
2. Linkar este doc a partir de `IMPRINT.md` na lane de docs final
   (fora do escopo desta lane; `IMPRINT.md` intocado aqui).
3. Antes de uso com perfil real: medir taxa de recusa por symlink em
   perfil envelhecido e o comportamento de restore após morte por crash
   (WAL não aplicado, §5.3) e após troca de máquina/usuário (§5.4).
4. Se a janela TOCTOU do rename (§5.2) deixar de ser aceitável, trocar
   por `renameat2` NOREPLACE atrás de dep mínima aprovada.
