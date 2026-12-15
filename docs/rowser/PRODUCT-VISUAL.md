# Rowser — conceito visual e intenção de produto (2026-12-15)

> **Status:** conceito visual fornecido pelo operador em 2026-12-15 (3 telas mobile:
> *1. Intent Launch*, *2. Parallel Swarm*, *3. Automated Packs*) adotado como **norte visual e de
> intenção de produto** para a construção da superfície humana do Rowser. Não é UI implementada, não
> altera decisões de arquitetura/fases (fases 0–5 CDP/extensão; Fase 6 só com P6-03; 35 tools default
> e flag OFF intactas) e não redesenha a marca original (`brand/` + [`BRAND.md`](BRAND.md)).
> Wireframe vetorial derivado: [`assets/product-visual-wireframe.svg`](assets/product-visual-wireframe.svg).
> Imagem de referência: anexada pelo operador na sessão de 2026-12-15 (3 mockups mobile em fundo
> claro; arquivo original não foi escrito em disco pelo harness; o wireframe e este contrato
> preservam conteúdo/layout/intenção).

## 1. Intenção de produto (o que o conceito afirma)

**Rowser não é uma janela de browser com botões de automação.** É um **console de operações de
agentes (agent swarm)** em que a pessoa declara a **intenção/resultado** em linguagem natural, o
Rowser monta um **Hunt** de N **Raptors** isolados e paralelos (cada um com seu **Flank**), mostra
o **swarm em tempo real** por Raptor (papel, fase, estado, capacidade) e transforma o que funcionou
em **Packs/automations reutilizáveis** (agendados ou por gatilho), com **Vault** (refs `vault://`,
nunca segredos) e **Metrics** (telemetria só de metadados) sempre a um toque.

Frases-guia do conceito:

- *"What are we running after today?"* — a entrada é **intenção**, não comando de tool, seletor CSS,
  URL crua ou JavaScript.
- *"4 instances running in parallel"* — o valor visível é o **paralelismo transparente e
  observável**, não o Chrome.
- *"Automations"* — o produto acumula **reuso operacional** (Pack agendado/por gatilho), não só
  sessões efêmeras.
- *"Pack ready · 64 slots"*, *"Flank: BR-SP"*, *"vault://airline/auth"* — a UI expõe a taxonomia
  real do motor (**Pack, Raptor, Hunt, Flank, Imprint, Flare, Vault, Metrics**) em linguagem de
  operação, sem jargão de protocolo.

O conceito é **mobile-first, calmo e operacional**: superfície clara (branco/cinza névoa), tipografia
deep slate, um único accent burnt rust para ação primária/progresso/aba ativa; cartões planos com
borda sutil; sem gradientes decorativos, sem mascotes extras; ícone/wordmark `rowser` pequenos no
topo (`ephemeral.co` como assinatura). Denso, mas legível em uma mão.

## 2. Sistema visual (tokens)

| Token | Valor | Uso no conceito |
|---|---|---|
| `bg.canvas` | `#F5F6F8` (claro névoa; extensão de UI do fundo claro primário da marca) | fundo das telas |
| `bg.surface` | `#FFFFFF` | cartões, input, listas, bottom nav |
| `text.primary` | `#0F172A` (Core Brand) | títulos, valores, ícones ativos |
| `text.secondary` | `#475569` (Tactical Slate) | subtítulos, status, metadados |
| `text.muted` | `#94A3B8` (Cool Steel) | placeholders, labels, itens concluídos |
| `accent` | `#D9531E` (Burnt Rust) | botão `→ Hunt`, FAB `+`, progresso, aba ativa, destaque |
| `border.subtle` | `#E2E8F0` (extensão de UI) | bordas/divisores de cartão/chip |
| `status.ok` | `#475569`/verde discreto se necessário | `● Pack ready`, `active` |
| radius | 12–16 px cartões; 10–12 px botões/chips; 999 px status/pílulas | — |
| spacing | grade 4/8 px; padding de tela 16–20 px; gap entre cartões 10–12 px | — |
| tipografia | sans geométrica; título de tela 22–26 bold; título de cartão 15–16 semibold; corpo 13–14; meta 11–12; uppercase pequeno em labels de seção | — |
| movimento | mínimo; transições de estado/progresso; sem animação decorativa | a11y/reduced-motion |

A paleta é a oficial de [`BRAND.md`](BRAND.md) (`#0F172A`, `#D9531E`, `#475569`, `#94A3B8`); os dois
tons claros de canvas/borda são extensão de UI, não mudança de marca. Símbolo = `logo-raptor`
original; não recriar/alterar o símbolo; no máximo o lockup pequeno já existente.

## 3. Telas do conceito

### 3.1 Tela 1 — *Intent Launch*

```
[ logo rowser / ephemeral.co ]            ● Pack ready · 64 slots
What are we running
after today?
┌────────────────────────────────────────────────┐
│ Comprar passagem SP-RJ mais barata             │
│ para sexta pós 18h                      [→ Hunt]│
└────────────────────────────────────────────────┘
Suggestions:  (Flight aggregation) (Lead extraction)
              (ERP invoice fetch)  (Site price monitor)
Recent:
  HUNT-740 · Completed
  HUNT-739 · Completed
[ Hunt ]  Packs   Vault   Metrics
```

- Topo: marca + assinatura `ephemeral.co`; à direita pílula de **readiness/capacidade**
  (`● Pack ready · 64 slots`).
- Hero: pergunta de intenção em duas linhas; campo multilinha com exemplo em linguagem natural e
  botão primário laranja `→ Hunt`.
- **Suggestions**: chips clicáveis que preenchem a intenção (casos de uso reais: agregação de voo,
  extração de leads, ERP/faturas, monitor de preço).
- **Recent**: últimos Hunts com id + estado (Completed/etc.) — continuidade e confiança.
- Bottom nav: `Hunt` (ativo), `Packs`, `Vault`, `Metrics`.
- Intenção: **time-to-intent** mínimo; nenhuma menção a browser/aba/CDP/MCP na superfície humana;
  o agente/MCP continua sendo a superfície programática, esta é a superfície da pessoa.

### 3.2 Tela 2 — *Parallel Swarm*

```
HUNT #741 · ACTIVE                          ⏱ 0:42s
4 Raptors
SP-RJ flight search & reservation                     65%
━━━━━━━━━━━━━━━━━━━━━━──────────
┌ Raptor 01 · Authentic Navigation      [thumb]┐
│ vault://airline/auth · active                │
│ Flank: BR-SP                                  │
└───────────────────────────────────────────────┘
┌ Raptor 02 · Search & AXTree Extraction [thumb]┐
│ Parsing 42 items · DOM stable                 │
│ Flank: BR-RJ                                  │
└───────────────────────────────────────────────┘
┌ Raptor 03 · Schedule Filter                   ┐
│ Scanning flights >18:00 · page 2              │
│ Flank: BR-MG                                  │
└───────────────────────────────────────────────┘
┌ Raptor 04 · Option Evaluation                 ┐
│ Compiling results · storing data              │
│ Flank: BR-SP                                  │
└───────────────────────────────────────────────┘
        4 instances running in parallel
[ Hunt ]  Packs   Vault   Metrics
```

- Cabeçalho: id do Hunt + estado `ACTIVE`, contagem de Raptors, relógio decorrido; objetivo/etapa
  atual + `65%` e barra de progresso.
- Cartões de Raptor (um por instância paralela): número + **papel da etapa** (navegação autêntica,
  busca/extração AXTree, filtro de agenda, avaliação de opções), **status/fase** (`active`,
  `Parsing 42 items · DOM stable`, `Scanning flights >18:00 · page 2`, `Compiling results ·
  storing data`), **Flank** (`BR-SP`/`BR-RJ`/`BR-MG`) e miniatura opcional (nunca frame de campo de
  senha revelado; B10).
- Rodapé da lista: `4 instances running in parallel`.
- Intenção: **transparência do swarm** — o operador vê quem está fazendo o quê, onde (Flank), com
  qual credencial lógica (`vault://…` só o ref), sem abrir logs. Onde houver Flare/captcha, o
  cartão do Raptor é o ponto natural de handoff (pausa só aquele Raptor; irmãos seguem).
- `vault://airline/auth` é **ref**, nunca valor; `active` é estado observável metadata-only.

### 3.3 Tela 3 — *Automated Packs*

```
Automations
🔎 Search workflows...
All (12)   Scheduled (4)   Completed (7)
┌ SP-RJ Friday Flight Scan                  ┐
│ Daily · 18:00 · 4 Raptors        [On] [Run]│
└────────────────────────────────────────────┘
┌ LinkedIn Lead Extraction                 ┐
│ Weekly · Monday · 8 Raptors           [Run]│
└────────────────────────────────────────────┘
┌ ERP Invoice Auto-Download                 ┐
│ Monthly · 2 Raptors · vault://erp    [View]│
└────────────────────────────────────────────┘
┌ Cloud Server Price Monitor                 ┐
│ Trigger: < $120 · 3 Raptors          [View]│
└────────────────────────────────────────────┘
                                           (+)
[ Hunt ]  Packs   Vault   Metrics
```

- Título `Automations`; busca; abas de filtro `All (12)`, `Scheduled (4)`, `Completed (7)`.
- Cartões de Pack: nome do workflow, cadência/condição (`Daily · 18:00`, `Weekly · Monday`,
  `Monthly`, `Trigger: < $120`), nº de Raptors, ref de vault opcional (`vault://erp`), toggle
  On/Off para agendados e ação contextual `Run`/`View`.
- FAB laranja `+` para criar Pack; bottom nav `Packs` ativo.
- Intenção: **reuso operacional** — o que foi feito uma vez vira Pack agendado/por gatilho; o Pack
  encapsula objetivo, Raptors/flanks, credenciais lógicas (`vault://`) e política de execução;
  superfície de controle de custo/frequência.

## 4. Intenção → primitivas reais do Rowser (mapa honesto)

| Conceito na UI | Primitiva existente hoje | Estado / gap |
|---|---|---|
| Intenção natural → `→ Hunt` | MCP `hunt` (`rowse.rs`), `HuntRequest`/`browser-pack` scheduler (`P1-07`/`P1-09`), `RaptorFactory` | Hunt recebe tasks estruturadas (id/url/flank; sem JS/eval/script); **parser/planejador de intenção** não existe — futuro, com allowlist/origem/escopo e sem furar guardrails |
| `● Pack ready · 64 slots` | `PackLimits`/semáforos RAII (`rowser-pack`), `Raptor`/`Hunt` states | Capacidade real existe no scheduler; **telemetria/endpoint de slots livres** para UI não existe |
| `HUNT #741 · ACTIVE`, timer, `65%` | `hunt_id`, `Hunt` modes (`CollectAll`/`FailFast`), telemetria metadata-only (`P1-13`), `Raptor` estados `Ready/Busy/Paused/Failed/Closed` | **Agregação de progresso** por Hunt/etapa não existe; ids/estados existem no motor; UI pode derivar de eventos/audit metadata-only |
| Cartões `Raptor 01…` papel/status | `spawn_raptor`/`destroy_raptor`, `raptor_id`, `RaptorSession` ator (`rowser-raptor`), `rowse_e2e`/`hunt` | Papéis/etapas (`Search & AXTree Extraction`, `Schedule Filter`…) são **copy de produto** sobre capacidades reais: percepção AX/SoM (`ax_snapshot`/`act`, Fase 3), Imprint (Fase 2), Flare/HumanControl (Fase 4/7) |
| `Flank: BR-SP` | `FlankConfig` por Raptor (TZ/locale/UA/viewport/geo/proxy/proxyRef), `launch_raptor`/`spawn_raptor` | Região é label de produto; isolamento real é processo-por-Raptor + Flank; proxy/egresso medido localmente (ressalvas Fase 1) |
| `vault://airline/auth` | `vault_fill`/`fill_secret` cego, refs `vault://` OpenBao, capability/lease (`rowser-vault`), TOTP | Ref exibível; **valor nunca renderizado**; UI de gestão/grants/Vault tab não existe (camada produto/cloud privada) |
| `Automations` / `Scheduled` / `Trigger` / `Pack` | Taxonomia **Pack** = control plane/filas/scheduler; `hunt` é sob demanda | **Packs automáticos** (agenda/trigger, histórico, toggle, billing/limites) não existem — backlog de produto/cloud privado (`cloud.ephemeral.co`), não muda fases 0–6 |
| `Metrics` tab | Telemetria metadata-only `P1-13`, audit `P4-06`/`P5-10`, `StreamMetrics`, soak/baselines | **UI/agregação/exports** não existem; regra: só metadados, nunca conteúdo/segredo/texto |
| `Flare` handoff (implícito no cartão do Raptor) | `request_flare`/`human_control`/`rowser-stream` (Fase 4/7), `take_pending_token` out-of-band | Superfície mobile de takeover/a11y é Fase 7 (H7-06); token nunca na UI; B10 antes de qualquer frame/captura |

## 5. O que existe hoje vs o que o conceito pede

**Existe (código/medição 2026-12-15):** motor Rust/MCP atrás de flag (35 tools default / 46–47 ON),
Raptors isolados, Flank, Imprint, percepção AX/SoM/`act`, Vault/TOTP, Flare/HumanControl com stream
loopback, auditoria metadata-only, CLI/MCP stdio; nenhum produto mobile/web/console.

**Não existe ainda (não prometer no conceito):** app mobile/web, API/DB multi-tenant/auth/RBAC,
planner de intenção natural→Hunt, agregação de progresso por Hunt/Raptor, Packs agendados/por
gatilho com histórico, UI de Vault/grants, UI de Metrics, billing/custos, push/notificações,
edição visual de Packs. O caminho de construção é a camada de produto/cloud privado
(`cloud.ephemeral.co`) sobre o motor, com o backlog da Fase 7 (`ROADMAP.md` §14) e gates do
operador (org/auth/deploy); **não** autoriza furar P6-03 nem alterar o default 35/flag OFF.

## 6. Guardrails de produto/segurança para a UI

1. **Intenção não vira JS/CSS arbitrário:** o texto do usuário é planejado para `HuntRequest`
   estruturado (url id/flank) com allowlist/origem; nada de `eval`/código da página como comando.
2. **Segredo nunca na tela:** `vault://…` aparece como ref/caminho lógico; valores só via
   `fill_secret` cego (`[hidden: N characters]`); B10 — campo de senha revelado nunca é capturado
   em frame/thumbnail/snapshot; “senha revelada = não capturar até mascarar”.
3. **Flare/HITL:** pausa só o Raptor/aba; irmãos seguem; token single-use out-of-band, nunca no
   corpo da UI/log/audit; UI mostra estado/audit metadata-only.
4. **Audit/Metrics metadata-only:** ids (`raptor_id`/`hunt_id`/`session_id`/`imprint_id`), origem,
   estado, TTL, contadores; nunca texto digitado, cookie, conteúdo de página ou segredo.
5. **Capacidade/custo visíveis:** `slots`, nº de Raptors, frequência de Pack e limites explícitos
   antes de `Run`; automação agendada exige política de custo/consentimento.
6. **A11y:** contraste (paleta oficial sobre claro), foco visível, alvos de toque ≥44 px,
   `aria-live` para estados do Hunt, teclado, `reduced-motion`, labels sem depender só de cor.
7. **Idioma:** conceito mostra copy EN no chrome da UI e exemplo PT-BR no input; decisão de
   i18n/locale fica para produto (não fixar só EN).
8. **Sem PII/segredo em mockups/reports/Drive:** um único ref `vault://` público de exemplo, sem
   nomes/e-mails/telefones reais.

## 7. Próximo passo (construção)

- **Curto prazo (doc/design):** usar este contrato + wireframe como régua de UX para qualquer
  superfície humana; docs lane/ROADMAP §15 aponta para cá; não implementar UI antes dos gates de
  produto/deploy (org/auth/cloud privado).
- **Quando a camada de produto abrir:** spec de API read-only de estado do Hunt (`hunt_id`,
  Raptors, estado, progresso, Flank, refs vault) + eventos SSE/WS metadata-only; depois Packs
  agendados/trigger com limites/custos; Vault/Metrics tabs; mobile a11y (H7-06) e handoff Flare.
- **Decisões do operador:** plataforma da UI (mobile/web), auth/tenancy, i18n, se `Automations`
  vira plano pago/limites, e prioridade versus Fase 6 (P6-03 segue intocado).

## 8. Conceito desktop/web — console em `my.ephemeral.co/rowser` (2026-12-15)

> **Status:** segunda imagem de conceito do operador (2026-12-15): janela de browser desktop em
> `my.ephemeral.co/rowser` com barra de abas `Hunt (New Command)` / `Swarm Execution
> (#HUNT-741)` / `Automated Packs (Workflows)`, mostrando as 3 views enfatizadas lado a lado na
> folha de conceito. **Não é UI implementada nem screenshot de produto**; é o mesmo norte de
> intenção da §1–§7 em shell desktop. Wireframe vetorial derivado (não é a imagem original):
> [`assets/product-visual-desktop-wireframe.svg`](assets/product-visual-desktop-wireframe.svg).
> As correções honestas **C9–C15** (§8.4) prevalecem sobre qualquer texto da imagem.

### 8.1 Relação com o conceito mobile (§3)

Mesma cadeia de intenção, outro shell:

| Mobile (§3) | Desktop/web (§8) | Intenção preservada |
|---|---|---|
| `1. Intent Launch` | Aba 1 `Hunt (New Command)` — card `1. HUNT (NEW COMMAND)` | declarar intenção → montar Hunt |
| `2. Parallel Swarm` | Aba 2 `Swarm Execution (#HUNT-741)` | swarm observável por Raptor |
| `3. Automated Packs` | Aba 3 `Automated Packs (Workflows)` — card `3. AUTOMATED PACKS` | reuso via Packs agendados/por gatilho |
| bottom nav `Hunt / Packs / Vault / Metrics` | **browser tabs** `Hunt / Swarm Execution / Automated Packs` | navegação primária vira tab de browser |
| `● Pack ready · 64 slots` | footer `● Pack ready · 64 isolated Raptors idle` | readiness/capacidade (ver C12) |
| FAB laranja `+`, ações `Run`/`View`, filtros `All (12) / Scheduled (4) / Completed (7)` | botão `+ New Pack`, ações `Run`, busca `Search automations...` (sem filtros na imagem) | criar/rodar Pack |

- **Vault/Metrics ausentes neste conceito desktop = gap/decisão** (não esquecimento silencioso):
  o mobile tinha tabs `Vault` e `Metrics`; o desktop mostra só Hunt/Swarm Execution/Automated
  Packs. Decisão do operador (§8.6): adicionar abas/nav secundária, ou deixar Vault/Metrics fora
  do v1 desktop. Até decidir, não desenhar Vault/Metrics como se existissem na imagem.
- A folha de conceito enfatiza as 3 views **lado a lado** sob um único chrome de browser
  (barra de endereço/abas). Num produto desktop real, tab de browser = uma view ativa por vez;
  o wireframe derivado mantém as 3 colunas lado a lado só por fidelidade à folha de conceito.
- Diferenças de copy vs mobile (fidelidade, não erro de transcrição): chips desktop são
  `Flight aggregation`, `Linkedin lead extraction`, `ERP invoice download`,
  `Competitor price monitoring` (mobile: `Lead extraction`, `ERP invoice fetch`,
  `Site price monitor`); papéis desktop são `Auth & Navigation`, `AXTree Extraction`,
  `Price Aggregation`, `Option Compiling` (mobile: `Authentic Navigation`,
  `Search & AXTree Extraction`, `Schedule Filter`, `Option Evaluation`); botão primário
  desktop é `Run Hunt` (mobile: `→ Hunt`).

### 8.2 Shell desktop (chrome da imagem)

- Janela de browser convencional, fundo claro/cartões, paleta oficial §2
  (`#0F172A`/`#D9531E`/`#475569`/`#94A3B8` sobre claro).
- Barra de abas: `Hunt (New Command)`, `Swarm Execution (#HUNT-741)`,
  `Automated Packs (Workflows)`.
- Barra de endereço: `my.ephemeral.co/rowser` — **hostname de conceito (C13)**.
- Sem bottom nav, sem `ephemeral.co` como assinatura visível no topo (o domínio da barra de
  endereço ocupa esse lugar na imagem).

### 8.3 As 3 views (textos/elementos da imagem)

#### Aba 1 — Hunt (New Command)

```
1. HUNT (NEW COMMAND)
What are we running after today?
Describe your goal. Rowser will orchestrate isolated parallel Raptors.
┌ Comprar passagem SP-RJ mais barata para sexta pós 18h   [Run Hunt]┐
(Flight aggregation) (Linkedin lead extraction)
(ERP invoice download) (Competitor price monitoring)
● Pack ready · 64 isolated Raptors idle
```

- Exemplo PT-BR no input é o mesmo caso do mobile; copy EN no chrome, PT-BR no exemplo
  (i18n sigue decisão aberta, §6.7). Botão laranja `Run Hunt`.
- Footer de readiness idêntico em intenção ao `64 slots` mobile — ver C12.

#### Aba 2 — Swarm Execution (#HUNT-741)

```
PACK #HUNT-741 · ACTIVE (4 Raptors Running) · 0m42s
Progress bar 65% complete
┌ Raptor 01 · Auth & Navigation ─────────────────────────────┐
│ vault://airline/auth · active        Flank: BR-SP-01       │
┌ Raptor 02 · AXTree Extraction ─────────────────────────────┐
│ Parsing 42 items · DOM stable        Flank: BR-RJ-02       │
┌ Raptor 03 · Price Aggregation ─────────────────────────────┐
│ Scanning flights >18:00              Flank: BR-MG-01       │
┌ Raptor 04 · Option Compiling ──────────────────────────────┐
│ Compiling results · storing data     Flank: BR-SP-02       │
4 isolated instances running on Chromium //content · 0 Flares
```

- Um cartão por Raptor: número + papel, estado/fase (`active`, `Parsing 42 items · DOM
  stable`, `Scanning flights >18:00`, `Compiling results · storing data`), Flank com sufixo
  numérico (`BR-SP-01` etc. — ver C14).
- Cabeçalho mistura `PACK #HUNT-741` (ver **C10**), relógio `0m42s` e progresso `65%`
  (**C15**); rodapé afirma `Chromium //content` (**C9**) e `0 Flares` (**C11**).

#### Aba 3 — Automated Packs (Workflows)

```
3. AUTOMATED PACKS
Automated Workflows                                   [+ New Pack]
🔎 Search automations...
┌ SP-RJ Friday Flight Scan ─ Daily · 18:00 · 4 Raptors      [toggle] [Run] ┐
┌ LinkedIn Lead Extraction ── Weekly · Monday · 8 Raptors    [toggle] [Run] ┐
┌ ERP Invoice Auto-Download ─ Monthly · 2 Raptors · vault://erp        [Run] ┐
┌ Cloud Server Price Monitor ─ Trigger: < $120 · 3 Raptors               [Run] ┐
```

- Mesmo portfólio de Packs do mobile (§3.3), agora todos com ação `Run` (mobile usava
  `Run`/`View`); toggle liga/desliga agendamento nos dois primeiros; `vault://erp` inline
  no terceiro (só ref, C14). Sem filtros `All/Scheduled/Completed` e sem FAB nesta imagem.

### 8.4 Correções honestas C9–C15 (imagem × repo real)

- **C9 — `Chromium //content` é falso hoje.** Footer da Aba 2 promete instâncias em
  `Chromium //content`. Fases 0–5 usam **Chromium headless processo-por-Raptor via
  CDP/extensão** (`browse-cdp`, `spawn_raptor`); `//content`/CEF é só **Fase 6, gated
  P6-03 intocado**. Não prometer `//content` na UI nem em copy de produto.
- **C10 — `PACK #HUNT-741` mistura a taxonomia.** Hunt = onda paralela sincronizada de
  N Raptors; Pack = control plane/coleção de automações. O cabeçalho da Aba 2 deve ler
  `HUNT #741` (ou separar Pack × Hunt explicitamente). `Automated Packs`/`Workflows` como
  copy de produto está ok. Próxima iteração do conceito deve corrigir o rótulo.
- **C11 — `0 Flares` não existe como métrica hoje.** Flare = handoff HITL efêmero; o
  contador na UI é conceito/futuro. Existem audit/EventLog **metadata-only**, mas nenhuma
  métrica `0 Flares` exposta. Não prometer o número.
- **C12 — `64 isolated Raptors idle` / `Pack ready` sem endpoint.** Capacidade/slots são
  reais no scheduler (`PackLimits`/semáforos), mas **endpoint/telemetria de slots idle
  para UI não existe**; `64` é ilustrativo, não capacidade fixa. Não fixar o número em
  copy/contrato.
- **C13 — `my.ephemeral.co/rowser` é domínio de conceito.** Hoje: docs em
  `rowser.ephemeral.co`, control plane privado em `cloud.ephemeral.co`. UI/auth/
  multi-tenant inexistentes; hostname final, auth e tenancy são **decisão do operador**
  (§8.6). O wireframe marca este ponto com `†`.
- **C14 — Flank IDs e `vault://` são labels/refs, não valores.** `BR-SP-01`/`BR-RJ-02`/etc.
  = label de produto (região+slot); Flank real = TZ/locale/UA/viewport/geo/proxy por
  processo-Raptor. `vault://airline/auth`/`vault://erp` = refs lógicas, nunca valor;
  segredo/B10 nunca na tela (§6.2). `Run Hunt`/`Run`/`+ New Pack` disparam Hunt/Pack
  **futuros**: planner intenção→Hunt estruturado não existe e JS/CSS arbitrário segue
  proibido (§6.1).
- **C15 — Relógio/progresso/etapas não existem agregados hoje.** `0m42s`, `65%` e etapas
  por Raptor são ilustrativos: estados de Raptor existem no motor, mas agregação de
  progresso por Hunt/Raptor não existe. Uma UI futura derivaria isso de telemetria
  metadata-only a construir (§7) — não desenhar os números como se já fossem medidos.

### 8.5 Tabela desktop → primitivas reais/gaps (complementa §4)

| Conceito desktop | Primitiva existente hoje | Estado / gap |
|---|---|---|
| Shell browser `my.ephemeral.co/rowser`, tabs Hunt/Swarm/Packs | Nenhuma UI web; CLI/MCP stdio atrás de flag | C13: domínio/auth/tenancy = decisão; UI inexistente |
| Aba 1 `Run Hunt` + chips de sugestão | MCP `hunt`, `browser-pack` scheduler (P1-07/P1-09) | C14: planner intenção→Hunt não existe; chips são copy |
| `● Pack ready · 64 isolated Raptors idle` | `PackLimits`/semáforos RAII | C12: sem telemetria/endpoint de slots idle; 64 ilustrativo |
| `PACK #HUNT-741 · ACTIVE`, `0m42s`, `65%` | `hunt_id`, modos `CollectAll`/`FailFast`, estados de Raptor | C10/C15: rótulo mistura Pack×Hunt; sem agregação de progresso/tempo |
| Cartões Raptor 01–04 (papel/estado/Flank) | `spawn_raptor`/`destroy_raptor`, ator `RaptorSession`, AX/SoM Fase 3, Imprint Fase 2 | Papéis = copy sobre capacidades reais (§4); C14 p/ Flank IDs |
| `vault://airline/auth` no cartão | `vault_fill`/`fill_secret` cego, refs OpenBao | Só ref exibível; valor nunca renderizado; tab Vault ausente no desktop |
| Footer `Chromium //content` | Chromium headless CDP processo-por-Raptor (Fases 0–5) | **C9: `//content` é Fase 6/P6-03 intocado — falso hoje** |
| Footer `0 Flares` | `request_flare`/`human_control` (Fase 4/7), audit metadata-only | C11: sem contador/métrica exposta hoje |
| Aba 3 Packs agendados/trigger + `+ New Pack` | Taxonomia Pack = control plane/scheduler; `hunt` sob demanda | Packs automáticos não existem — backlog cloud privado (§4/§5) |
| *(ausente)* Vault / Metrics tabs | Vault refs/audit existem no motor; telemetria P1-13 | Gap desktop: decidir abas (§8.1/§8.6); UI não existe |

**Relação com [`RESEARCH-INTERVENTION-BRIDGE.md`](RESEARCH-INTERVENTION-BRIDGE.md):** este
console desktop é a **superfície de operação** (para onde vou: intenção, swarm, Packs
reutilizáveis); a ponte de intervenção é a **superfície de bloqueio** (só quando um Raptor
para pedindo humano: CAPTCHA, aprovações de segredo/TOTP). O cartão do Raptor na Aba 2 é o
ponto natural para abrir o handoff daquele Raptor — pausa só ele, irmãos seguem, token
single-use out-of-band nunca na UI (§6.3).

**Guardrails desktop (somam §6):** segredo só como ref `vault://` e B10 antes de qualquer
thumbnail/frame; audit/Metrics metadata-only; a11y (§6.6) também em tabs de browser (foco
visível, `aria-live` para estado do Hunt, teclado entre abas); intenção nunca vira JS;
`//content` (C9) não prometido; números C11/C12/C15 só entram na UI quando houver
telemetria real por trás deles; domínio C13 só após decisão de auth/tenancy.

### 8.6 Decisões do operador / próximo passo (desktop)

- **Decisões:** hostname final (`my.ephemeral.co` vs `rowser.ephemeral.co` vs
  `cloud.ephemeral.co`), modelo auth/tenancy da UI, Vault/Metrics entram no v1 desktop?,
  corrigir `PACK #HUNT-741` → `HUNT #741` na próxima imagem de conceito, e se os números
  ilustrativos (64 idle, 0 Flares, 65%, 0m42s) viram métricas reais ou somem da copy.
- **Próximo passo:** nada de UI antes dos gates de produto (§7); quando a camada de produto
  abrir, a API read-only de estado do Hunt + telemetria metadata-only (slots, progresso,
  contadores) alimenta as Abas 1–2, e o scheduler de Packs alimenta a Aba 3 — sempre sobre
  o motor atual, sem tocar P6-03/`//content` (C9) nem o default 35 tools/flag OFF.

Links: [`BRAND.md`](BRAND.md) · [`ARCHITECTURE.md`](ARCHITECTURE.md) · [`ROADMAP.md`](ROADMAP.md)
§14–§15 · [`HUMAN-CONTROL.md`](HUMAN-CONTROL.md) · [`SECURITY.md`](SECURITY.md) ·
[`RESEARCH-INTERVENTION-BRIDGE.md`](RESEARCH-INTERVENTION-BRIDGE.md) ·
[`assets/product-visual-wireframe.svg`](assets/product-visual-wireframe.svg) (mobile) ·
[`assets/product-visual-desktop-wireframe.svg`](assets/product-visual-desktop-wireframe.svg) (desktop).
