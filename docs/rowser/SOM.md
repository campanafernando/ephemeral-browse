# SOM — Set-of-Mark sob demanda no `screenshot` (P3-08)

> Lane `p3-som` (Fase 3, Perception). Base `rowser-integration` @ `9d9e5f6`; código da
> lane @ `30a189a` (commit local, sem push/merge). PT-BR; ids EN.
> Implementação: `rust/crates/browse-capture/src/som.rs`; wiring em
> `rust/crates/browse-capture/src/screenshot.rs`; testes em
> `rust/crates/browse-capture/tests/som.rs` + unidade em `som.rs`.

## 1. Contrato

`screenshot` ganhou **uma opção booleana** `som` (default `false`), não uma tool nova:

```json
{ "tab": 1, "som": true }
```

- **Só viewport PNG**: recusa (`som works on viewport PNG screenshots only`) com
  `format` jpeg/webp, `fullPage`, `clip`, `ref`/`selector`; incompatível com `labels`
  (`use either labels or som, not both`). `scale` css/device e `path` (salvar) valem.
- **Sob demanda / nunca percepção primária**: `snapshot`/`ax_snapshot` continuam o
  caminho principal; `som` é auxiliar visual. A contagem de tools fica intacta
  (11 em `browse-capture::tools()`; 35/36 OFF e 46/47 ON no relay inalterados).
- **Nada é adicionado à página**: o overlay é desenhado no PNG em Rust (glifos/tag de
  `labels.rs`, sem script de seleção).
- Retorno do summary do screenshot:
  `som: [{ n, backend_node_id, role, name, bounds: {x, y, width, height} }]`,
  numerado 1..N, ordenado por posição de leitura (topo, esquerda, backend id), cap
  `MAX_NUMBERS = 80`. `bounds` é **viewport CSS pixels** (como
  `getBoundingClientRect`): clicar no centro acerta o elemento com as mouse tools.
- `name` é truncado a `MAX_NAME_CHARS = 80`. O mapa **nunca** carrega `value` nem
  `valueText`: do AX tree só `role`, `name` e `backendDOMNodeId` são lidos.

## 2. B10 antes de qualquer captura

Ordem obrigatória em `ScreenshotTool::call`: `browse_page::refuse_if_password_revealed`
primeiro (`screenshot.rs:239`; guard em `browse-page/src/secret.rs:539`, mensagem
genérica `REVEALED_PASSWORD_REFUSAL`), depois parse de args, captura e leitura AX.
Campo password preenchido e revelado (`type` ≠ `password`, visível) → `som:true`
recusa com erro genérico, **sem imagem e sem mapa**; re-mascarado, volta a funcionar.
Pixels não são redigidos: por isso o guard vem antes de capturar/ler AX. Coberto por
`som_refuses_a_revealed_password_before_capture_in_chrome` (canário em campo real;
nunca aparece no output/mapa).

## 3. Pipeline

1. B10 (acima).
2. Captura viewport pelo pipeline `capture` já existente (escala CSS normalizada).
3. `Accessibility.getFullAXTree` via `TabDriver::protocol_send`.
4. Filtro (`som::candidates`): ignora `ignored`, exige role interativo
   (button/link/textbox/searchbox/combobox/listbox/checkbox/radio/switch/slider/
   spinbutton/menuitem*/tab/option), exige `backendDOMNodeId`, deduplica por id.
5. Bounds (`som::viewport_bounds`): `DOM.getBoxModel` (quad `border`, fallback
   `content`; coordenadas já em viewport CSS) → fallback `DOM.getContentQuads`
   (coordenadas de documento; subtrai `page_x/page_y` do viewport).
6. `som::assemble`: recorta no viewport (interseção > 1 px), ordena estável, capa 80 e
   numera 1..N.
7. `som::draw`: tag numerada no topo-esquerdo do elemento sobre o PNG; re-encoda.

## 4. Limites conhecidos

- Só **viewport PNG** (sem fullPage/clip/elemento; como `labels`).
- **Main frame**: `getFullAXTree` na sessão principal; nós de OOPIF podem vir sem
  bounds resolvíveis e são omitidos (mesma limitação documentada do `ax_snapshot`).
  Iframe same-process aparece quando o `backendNodeId` resolve na sessão principal.
- Cap 80 números; tags podem sobrepor em elementos muito próximos (mesmo
  comportamento de `labels`).
- Nomes truncados; `name` de campo password é o rótulo acessível, nunca o valor.
- B10 cobre campos preenchidos via `fill_secret` (registry da aba), o mesmo escopo
  das outras capturas.
- Elementos fixos/sticky entram nas coordenadas do viewport (correto por definição).

## 5. Evidência medida (2026-12-15)

```text
F   cargo fmt --all -- --check                                        exit 0
G1  cargo clippy -p browse-capture --all-targets --locked -- -D warnings   exit 0
T1  cargo test -p browse-capture --test som --locked -- --test-threads=1   6 passed / 0 failed
T2  cargo test -p browse-capture --lib --locked -- --test-threads=1        72 passed / 0 failed
REG cargo test -p browse-capture --locked -- --test-threads=1              91 passed / 0 failed
    (72 lib + 7 blind_guards + 6 live + 6 som)
```

- Chrome headless pinado `/tmp/opencode/chrome/chrome-linux64/chrome`;
  `BROWSE_TEST_CHROME`/`OPENCODE_BROWSER_CHROME` idem; `--test-threads=1`.
- Logs: `/tmp/opencode/p3-som-logs/{fmt,clippy,lib-tests,som-tests,regression}.log`.
- Código @ `30a189a` (base `9d9e5f6`); sem push/merge/deploy.
- Testes nomeados: `som_marks_interactive_elements_on_a_viewport_png_in_chrome`,
  `som_false_or_absent_keeps_todays_output_in_chrome`,
  `som_restrictions_are_user_errors_in_chrome`,
  `som_bounds_follow_the_scroll_offset_in_chrome`,
  `som_refuses_a_revealed_password_before_capture_in_chrome`,
  `som_is_an_option_not_a_new_tool`.

## 6. Próximo passo

- Integração: documentação da tool (`TOOLS.md`) e contagem do relay; validação em
  `rowse_tools` se o `screenshot` do relay expõe `som` (a tool é a mesma).
- P3-09/P3-10/P3-11 seguem pendentes (corpus/tokenizer, round-trip, bench/caps AX).
