# Rowser — Workflow Rust × Automação de Browser × UI/UX para Leigos (research, 2026-12-15)

> **Status:** research/docs. Preserva a tese e as etapas A–D da nota do operador
> ("Workflow Consolidado: Rust × Automação de Browser × UI/UX para Usuários Leigos",
> research externa sem acesso ao repo) e refina cada afirmação contra o escopo e o
> momento reais: `rowser-integration` @ `bfc1628`, Fase 4 medida tecnicamente com
> ressalvas, **sem UI**. Não implementa nada, não altera fases/gates e não inventa
> primitivas. Marcadores: **[E]** medido/lido nesta lane · **[C]** código/doc local ·
> **[P]** proposta (não é fato nem medição).
> Liga, sem reescrever: [`RESEARCH-INTERVENTION-BRIDGE.md`](RESEARCH-INTERVENTION-BRIDGE.md)
> (ponte/fila de exceções; C1–C8; gap C3), [`RESEARCH-BRIDGE-ARCHITECTURE.md`](RESEARCH-BRIDGE-ARCHITECTURE.md)
> (fronteira razão/execução/fila/humano; semântica de handoff; observabilidade
> metadata-only; Native Messaging não adotado sem gatilho/ADR),
> [`PRODUCT-VISUAL.md`](PRODUCT-VISUAL.md) §1–§8 (mobile+desktop; C9–C15; UI inexistente),
> [`HUMAN-CONTROL.md`](HUMAN-CONTROL.md), [`SECURITY.md`](SECURITY.md),
> [`CDP-LIMITS.md`](CDP-LIMITS.md), [`ROADMAP.md`](ROADMAP.md) §12/§14/§15.
> Sem segredo/PII/handle real em nenhum exemplo — só placeholders e refs `vault://…`.

## 1. Tese central (preservada da nota do operador)

Unir **motor+ponte em Rust** (baixo overhead, tipagem forte, ciclo de vida,
concorrência/streams sem runtime pesado) com **padrões de UI/UX para leigos**
(conversacionais/assistivos tipo Gemini): o sistema executa o fluxo sozinho em
background, traduz a complexidade técnica em linguagem humana e interrompe a
pessoa **apenas em exceção/alto impacto** — CAPTCHA, login/2FA, aprovação de
segredo/TOTP, handoff explícito para o browser convencional.

Refinamento [E]/[C] sobre a tese, em uma frase: o motor Rust já existe e é a
parte medida; a camada "traduzir para o leigo" **não existe como UI** — existe
o vocabulário fechado de estados/audit do qual uma tradução determinística pode
ser construída depois (§5), e construir essa tradução a partir de metadados
fechados (nunca de texto de página ou LLM livre) é requisito de segurança, não
gosto de copy.

## 2. Anatomia ponta a ponta (A–D preservadas, verificadas)

### A) Preparação/isolamento

Nota do operador: runtime coordena sessões/contextos isolados via CDP ou
WebDriver BiDi (e, com extensões, Native Messaging com framing
tamanho+JSON sobre stdio, logs em stderr/arquivo para não corromper o canal);
orçamento de autonomia e baixo ruído; tradução de estado técnico (rede,
DOM/AXTree, sessão, fila) em estados legíveis sem jargão.

Verificação [E]/[C]:

- **15 crates** `browse-*` + `rowser-*` (9 `browse-*` incl. o binário `browse` +
  6 `rowser-*`: flare/imprint/pack/raptor/stream/vault), workspace **v0.4.0**
  (`rust/Cargo.toml`). Chromium headless **processo-por-Raptor** via CDP
  (`browse-cdp`) e extensão **protocolo v3** (`EXTENSION_PROTOCOL_VERSION = 3`);
  Firefox via **BiDi** (`browse-bidi`). Relay/extensão **sem**
  `Target.createBrowserContext` (recusado `-32000`; guardrail em
  `browse-relay/src/guardrails.rs`) — isolamento é processo, não
  BrowserContext ([`CDP-LIMITS.md`](CDP-LIMITS.md) §4; correção C2 de
  `RESEARCH-INTERVENTION-BRIDGE.md`).
- **Native Messaging não é usado** [E]: `public/manifest.json` sem permissão
  `nativeMessaging`; nenhum `connectNative` no código; crate/exemplo de
  Native Messaging fora do `Cargo.lock`. Decisão herdada: **não adotar sem
  gatilho + ADR + bench** contra o relay HTTP/WS atual
  ([`RESEARCH-BRIDGE-ARCHITECTURE.md`](RESEARCH-BRIDGE-ARCHITECTURE.md) §4). A
  lição de framing da nota fica registrada como requisito futuro: se um dia for
  adotado, **logs em stderr/arquivo, nunca no canal** (stdout corrompe o
  framing tamanho+JSON).
- **`//content` só Fase 6/P6-03 intocado** [C]: fases 0–5 são CDP/extensão/BiDi;
  P6-01 medido em 1 host, corpus formal ≥200 sessões pendente
  ([`ROADMAP.md`](ROADMAP.md) §12-Fase 6; correção C9 de `PRODUCT-VISUAL.md` §8.4).
- **Orçamento de autonomia / baixo ruído** [C]: existe como limite de recurso,
  não como orçamento de interrupções — `PackLimits {max_raptors: 16,
  max_contexts: 32, max_cdp_inflight: 128}` (defaults, `rowser-pack/src/limits.rs`)
  com semáforos RAII; sem pendência, a tela da ponte deve ficar calma
  ("Nada aguardando você", `RESEARCH-INTERVENTION-BRIDGE.md` §5). Orçamento de
  **interrupção** (quantas vezes pode acordar a pessoa, quiet-hours) não existe
  — gap tratado em §7 [P].

Estado técnico → legível: ver tabela determinística na §5. A matéria-prima já é
metadata-only e fechada por desenho: `LeaseState`/`RaptorState`/`HuntStatus`
são enums serializados `snake_case`; audit é de campos fechados
(`AuditRecord`, `EventLog`, `VaultAuditRecord`) — ids, origem, estado, tempo,
desfecho; nunca token, texto digitado, cookie, segredo ou frame
(`rowser-stream/src/state.rs:143-154`, `rowser-flare/src/audit.rs`,
`rowser-vault/src/audit.rs:169-178`).

### B) Detecção de gatilho / intervenção mínima

Nota do operador: pausa só em gatilho explícito de baixa-confiança/bloqueio
anti-bot/ação sensível/irreversível — CAPTCHA/slider/desafio visual;
login/2FA/TOTP/liberação/confirmação de segredo; ações de alto impacto (envio,
pagamento, alteração de conta/permissão).

Verificação: os dois primeiros grupos **existem**; o terceiro **não existe como
gate de negócio** — é o maior gap desta seção (§6) [E]/[C]:

| Gatilho | Primitiva real | Estado |
|---|---|---|
| Desafio anti-bot interativo | `browse-page/src/challenge.rs`: `classify()` por vendor/kind (`cloudflare`, `perimeterx`, `datadome`, `akamai`, `imperva`, `aws-waf`, `hcaptcha`, `recaptcha`, `generic` × `interactive`/`non-interactive`/`block`); `detect()` espera `non-interactive` até o orçamento (`wait_ms()`, env, default 15 s, teto 60 s) e recomenda `handoff` ou `stop` | Existe [C] |
| Pausa HITL por Raptor/aba | `request_flare` unificado ao `HumanControl` via `FlareActor` (dono único do lease); card in-tab/WS stream; `GatedTab` + gate `protocol_send` no dispatch e `execute` aninhado via `check_lease` (`browse-script/src/host.rs`, `browse-relay/src/browser.rs`) | Existe; aceite técnico com ressalvas (§3) [C] |
| Login/2FA/consentimento (humano) | `human_control` com `challenge_kind` fechado na tool (`captcha`, `2fa`, `consent`, `generic` default — `browse-relay/src/human_control.rs`) + lease `Paused` aguardando humano | Existe como takeover; **não** há detector genérico de "página de login" — quem declara o kind é o chamador/agente [C] |
| Segredo/TOTP | `vault_fill` delega `fill_secret` cego (ref `vault://…`, `[hidden: N characters]`); `vault_totp` RFC 6238 single-use, código só dentro de `SecretValue` zeroizado; wiring vivo emite `VaultAuditRecord` por desfecho (`browse-relay/src/serve.rs`, `log.rs`) | Existe [C] |
| **Ação de alto impacto** (envio/pagamento/mudança de conta/permissão) | — | **Não existe gate de negócio.** Há guardrails de mecanismo (read-only por aba, lease de escrita, gate de pausa, proibições CDP destrutivas no relay) mas **nenhuma classificação semântica da ação da página**. Proposta segura na §6 [P] |

Distinção que a UX deve preservar [P]: **gatilho de baixa confiança** (o sistema
não sabe se pode seguir — CAPTCHA, desafio desconhecido) ≠ **ação irreversível**
(o sistema sabe o que vai fazer e o efeito não volta — enviar, pagar, alterar
permissão). O primeiro pede "resolva para mim"; o segundo pede "confirme com
origem, escopo e expiração visíveis". Misturar os dois na mesma copy é o erro a
evitar (§6, UX-03/UX-07).

### C) UI/UX para leigos (Gemini/HITL)

Nota do operador: estado calmo por padrão (sem pendência = tela limpa, sem logs
brutos); sugestão/confirmação/execução + chips de ação rápida; mostrar o porquê
em 1 frase curta + contexto mínimo + ações de peso equilibrado
(Resolver/Aprovar, Pular/Cancelar, Assumir no navegador), combatendo o clique
automático por viés de automação; progressive disclosure (IDs de sessão, origem
do processo, logs, estado do motor recolhidos sob seções opcionais).

Refinamento [C]/[P]:

- **Não há UI hoje** — nem mobile, nem desktop, nem ponte. `PRODUCT-VISUAL.md`
  §1–§8 e `RESEARCH-INTERVENTION-BRIDGE.md` são conceitos/wireframes (C12/C15:
  números como `64 slots`, `65%`, `0 Flares` são ilustrativos, sem telemetria
  por trás). Tudo desta seção é **spec para a camada de produto futura**
  (Fase 7/H7-06 + cloud privado), não descrição de tela existente.
- Padrões que ficam [P]: calmo por padrão; **um** item ativo por vez; porquê em
  1 frase curta derivada de template fechado (§5); chips de ação rápida;
  progressive disclosure para ids/logs/estado do motor.
- Anti-viés-de-automação, endurecido [P]: o padrão "um clique aprova" é o
  inimigo. Para item comum (desafio), Resolver/Pular com peso visual
  equilibrado. Para item de segredo ou de alto impacto, **não** há botão
  primário único otimista: a tela mostra origem + escopo + expiração + ref
  `vault://` (nunca o valor) e exige confirmação explícita (§6). Pular registra
  desfecho no audit metadata-only — pular nunca é silencioso
  (`RESEARCH-INTERVENTION-BRIDGE.md` §5: transições proibidas).
- O que a tela **nunca** mostra [E] (guardrails, [`SECURITY.md`](SECURITY.md)):
  valor de segredo, código/seed TOTP, token de takeover (OOB, single-use),
  senha em texto claro — **B10**: com campo revelado, nenhum
  snapshot/screenshot/recording/HAR/eval da aba; pixel não é redigido, a única
  proteção é não capturar/publicar (B10 wired no stream via `FrameGate`).

### D) Resolução pontual, handoff de browser e retomada

Nota do operador: a pessoa resolve só o item enfileirado e o runtime retoma do
ponto exato; redirecionamento para o browser principal (transmissão completa)
com extensão instalada, com aviso de que transmissão humana completa não é
recomendada para grandes automações; desfecho compreensível e retorno ao
pipeline ou encerramento claro.

Refinamento [C]: a retomada determinística **existe no motor** — `release` →
`verifying` → `resumed` (terminal deste challenge), irmãos nunca param
(`flare_acceptance`: 3 Raptors Chrome real, A pausa/resume, B/C completam;
ressalva: card headless, sem operador real — H7-15 segue aberto). O
**redirecionamento de transmissão completa para o browser principal não existe**
(gap **C3**): hoje há takeover por Raptor/aba via `rowser-stream` (WS/JPEG
loopback, token OOB) e aba emprestada via extensão (`handoff` legado,
`lent`) — dois mundos separados, perfis separados, **nada migra**
cookies/abas/estado entre eles (§8). Desenhar o botão C3 como se existisse é
proibido pela própria research da ponte: ou desabilitado com selo de gap, ou
omitido até decisão (§10).

## 3. Momento real (2026-12-15, `rowser-integration` @ `bfc1628`) [E]/[C]

| Peça | Estado medido | Ressalva honesta |
|---|---|---|
| Motor | 15 crates, v0.4.0; CDP processo-por-Raptor + extensão protocolo v3 + BiDi; 35 tools default, flag Rowser OFF intacta | Sem `createBrowserContext` no relay/extensão; `//content` Fase 6/P6-03 intocado |
| Fase 4 — pausa HITL | `request_flare` unificado ao `HumanControl` (`FlareActor`); card in-tab / WS stream; lease por `(raptor, tab, origin)`; `GatedTab`/gate `protocol_send` + `execute` aninhado via `check_lease`; token OOB single-use **renovável** em `Paused` expirado (`auth_renewed`, `view:"renewed"`, `token_renewed:true` — deadline da pausa intacto); B10 no stream; `PauseJournal` metadata-only single-host (atômico 0600, reap após restart); reconciliação de audit `EventLog`/`AuditRecord`; `flare_acceptance` 3 Raptors Chrome real | Fase 4 **não declarada fechada** (`ROADMAP.md` §12): ressalvas de aceite formal do operador; card headless ≠ operador real (H7-15); TTL token×pausa/chave em memória/journal single-host abertos |
| Fase 5 — vault | `ScopedSecretRegistry` por aba (zeroize/quotas) + `VaultAuditRecord` de campos fechados **vivos no caminho** (dispatch emite por desfecho de `fill_secret`/`vault_fill`/`vault_totp`) | Divergência registrada: `VAULT-AUDIT.md` (p5-wiring) marca G1/G2 **fechados no caminho vivo** com residuais (componente Raptor fixo `"tab"` por instância; `jti_hash` omitido no dispatch; `execute` interno sem linha de audit); o texto de `ROADMAP.md` §12-Fase 5 e `SECURITY.md` ainda diz "wiring pendente". Esta lane **não edita** esses docs (fora do escopo); a verdade de código é a da p5-wiring |
| Fase 3 — percepção | AX/SoM (`ax_snapshot`/`act`), tokens de percepção medidos | Não é superfície de UI; é a matéria-prima que um futuro cartão de Raptor resumiria |
| Fase 6 | P6-01 baseline 1 host (Chrome 159); corpus formal ≥200 sessões **pendente** | P6-02 só com gatilho medido; P6-03 = decisão do operador |
| UI/produto | **Inexistente.** Conceitos: `PRODUCT-VISUAL.md` (mobile §3 + desktop §8, C9–C15), ponte (`RESEARCH-INTERVENTION-BRIDGE.md`, C1–C8) | Nenhum número dos conceitos (64 idle, 0 Flares, 65%, 0m42s) tem telemetria real por trás (C11/C12/C15) |

## 4. Os 4 pontos críticos (preservados) → onde são tratados

1. **Fricção de handoff/retorno** — previsibilidade de estado/sessão quando o
   humano assume a aba e volta ao fluxo → §8 (perfis separados, C3 gap, retomada).
2. **Anti-fadiga em filas** — agrupar/priorizar bloqueios por processo/urgência
   sem interromper fora de hora nem ignorar críticos → §7 (fila real hoje é por
   lease, sem fila UI; `wait_ms`/`depth` são gaps a derivar, não campos).
3. **Limites de tradução sem perda de contexto** — resumir o motivo sem esconder
   o essencial para decisão segura → §5 (template determinístico de metadados
   fechados + nunca-esconder lista) e §6 (alto impacto).
4. **Fronteira de escala** — sinalizar o limite entre supervisão pontual e alto
   volume → §9 (copy obrigatória C11/C12/C15, `PackLimits` reais vs mock).

## 5. Tradução de estado técnica → leiga (determinística, metadados fechados)

**Regra de ouro [P, requisito para qualquer UI futura]:** toda frase mostrada à
pessoa é montada de um **template determinístico** alimentado **somente** por
metadados fechados do motor (enums de estado, `challenge_kind` fechado, origem
normalizada `scheme://host`, timestamps, ids opacos, desfechos de enum). Nunca:

- texto de página (título, `signal` do detector, corpo) — página é entrada não
  confiável: prompt-injection, spoof ("seu banco pede…") e PII vazam por aí;
- texto livre de LLM sobre a página — mesma classe de risco, mais
  não-determinismo;
- valor de segredo, código TOTP, token, ou qualquer campo fora do conjunto
  fechado (o audit já rejeita campo extra/duplicado: `VaultAuditRecord::
  from_field_pairs`, `EventLog` de 7 campos).

Origem exibível = saída de `origin_of()` (`browse-page`/`challenge.rs`):
`scheme://host[:port]`, sem userinfo/path/query/fragment (path pode carregar
token). Vendor/kind do detector são enums fechados — exibíveis; `signal` (texto
de até 160 chars derivado da página) **não** é exibível ao leigo.

### 5.1 `LeaseState` (9 estados — `rowser-stream/src/state.rs:30-49`)

| Estado real | Leigo PT-BR | EN | Pessoa vê / faz |
|---|---|---|---|
| `running` | Em andamento | Running | Nada — tela calma, sem pendência |
| `challenge_detected` | Precisa de atenção | Needs your attention | Item entra na fila; ainda sem ação exigida |
| `handoff_requested` | Aguardando você | Waiting for you | "O trabalho parou só neste processo. Você pode resolver quando quiser." |
| `paused` | Aguardando você | Waiting for you | Idem + tempo restante até expirar (deriva de `expires_unix`) |
| `human_active` | Você está no controle | You're in control | "Devolva o controle quando terminar — o trabalho continua sozinho." |
| `verifying` | Devolvendo o controle | Handing back | Transitório; ações desabilitadas (anti duplo-clique) |
| `resumed` | Concluído — continuando sozinho | Done — continuing on its own | Fecha o item; próximo da fila assume visivelmente |
| `failed` | Não foi possível concluir | Couldn't be completed | Motivo fechado (`outcome`: ex. `human_disconnected`, revogado); nunca texto livre |
| `expired` | Expirado | Expired | "Este pedido venceu. Se ainda precisar, o trabalho vai pedir de novo." — nunca reativar token vencido |

`agent_paused=true` em `handoff_requested|paused|human_active|verifying` é a
única parte que a copy precisa refletir como consequência ("só este processo
parou; os outros continuam") — fato provado em `flare_acceptance`, não promessa.

### 5.2 `RaptorState` (5 — `rowser-raptor/src/state.rs:12-26`) e `HuntStatus` (5 + modos)

| Real | Leigo |
|---|---|
| `Ready` | Pronto |
| `Busy` | Trabalhando |
| `PausedForHuman` | Pausado esperando você |
| `Failed` | Com problema (detalhe só no progressive disclosure) |
| `Closed` | Encerrado |
| `HuntStatus::Completed` | Concluído |
| `HuntStatus::PartialFailure` (`CollectAll`) | Concluído com falhas em parte |
| `HuntStatus::FailedFast` (`FailFast`) | Interrompido na primeira falha |
| `HuntStatus::Cancelled` | Cancelado |
| `HuntStatus::TimedOut` | Tempo esgotado |

Modos `CollectAll`/`FailFast` nunca aparecem crus ao leigo; viram a consequência
("os outros processos continuam" × "o conjunto parou na primeira falha").

### 5.3 `challenge_kind` (fechado na tool) + kinds do detector + desfechos de fill/TOTP

| Metadado fechado | Leigo (template) |
|---|---|
| `challenge_kind=captcha` | "Verificação de segurança (desafio visual)" |
| `challenge_kind=2fa` | "Confirmação em duas etapas" |
| `challenge_kind=consent` | "Sua permissão é necessária" |
| `challenge_kind=generic` (default) | "Algo precisa da sua mão neste processo" |
| detector `kind=interactive` | "O site está pedindo uma verificação que só uma pessoa resolve" |
| detector `kind=non-interactive` | (silêncio — o sistema espera o orçamento `wait_ms` sozinho; só vira item se não limpar) |
| detector `kind=block` | "O site recusou a visita. Não vamos insistir." (recomendação `stop`; nunca retry-loop − §B) |
| `vault.fill_succeeded` | "Credencial aplicada sem mostrar o valor" |
| `vault.fill_refused` + `reason` fechado | "Não aplicamos a credencial: {motivo fechado}" |
| `vault.unavailable` | "Cofre indisponível no momento" |
| `vault.registry_cleared` | (progressive disclosure apenas) |
| TOTP aprovado | "Código de confirmação aplicado uma única vez" — **nunca** o código |

### 5.4 Nunca esconder (mesmo resumindo)

Origem (`scheme://host`), ação irreversível quando declarada (§6), escopo do
pedido (qual processo/Raptor, em linguagem de produto), expiração (tempo
restante até `expires_unix`), ref `vault://<app>/<nome>` (só o ref — **nunca o
valor**), e B10 (se a tela não pode mostrar/capturar por senha revelada, diz
isso em vez de tela vazia misteriosa). Progressive disclosure [P]: ids de
sessão/challenge, `tab_hash`/`jti_hash`, logs de audit, estado do motor
(`PackLimits`, semáforos) ficam sob "Detalhes", recolhidos por padrão — com
i18n PT-BR/EN nos templates (chaves por estado/kind, nunca tradução de texto de
página). Testes-objetivo futuros: golden templates por estado (UX-01/UX-07).

## 6. Gatilhos e política de alto impacto (gap + proposta segura)

### 6.1 O que existe

Mecanismo, não negócio: read-only por aba recusa comandos destrutivos de CDP;
lease de escrita (`OPENCODE_BROWSER_LEASE_ENFORCE`) recusa escrita sem posse;
gate de pausa recusa tools de página durante takeover (allowlist mínima de
bookkeeping); B10 recusa captura com senha revelada; `fill_secret` cego e
single-use. Nada disso sabe que um clique em "Pagar" é diferente de um clique
em "Avançar" [E].

### 6.2 O que falta

Nenhuma declaração de política "esta ação é de alto impacto" em Hunt/Pack/tool.
Heurística por texto de página ("botão diz Pagar") é explicitamente **rejeitada**
como desenho [P]: texto é spoofável, muda por idioma/site e vira JS arbitrário
disfarçado — proibido pelo guardrail de intenção (`PRODUCT-VISUAL.md` §6.1:
intenção nunca vira JS/CSS arbitrário).

### 6.3 Proposta segura [P] (vira UX-03; depende de decisão do operador)

1. **Declaração explícita na fonte:** quem monta o Hunt/Pack declara, por enum
   fechado, a classe de cada passo/ação (`read_only`, `interact`, `submit`,
   `payment`, `account_change`, `permission_change`) — ou um grant por
   (origem, ação) de allowlist. Sem declaração = classe mínima; nunca inferir
   da página.
2. **Gate antes da ação:** classe alta exige aprovação Flare (`human_control`)
   com o cartão mostrando origem, escopo, expiração e consequência em template
   fechado ("Você vai confirmar um pagamento neste site. Isso não pode ser
   desfeito.") — nunca a partir de copy da página. Aprovação single-use,
   auditada como os eventos de lease/vault existentes.
3. **Sem JS arbitrário:** a declaração é dado estruturado validado como
   `HuntRequest` (ids/url/flank), não código; o `act` existente já recusa
   seletor CSS/nome/id da página e revalida alvo antes do dispatch — a política
   se apoia nesse seam, não abre outro.
4. **Baixa-confiança ≠ irreversível:** CAPTCHA/desconhecido pausa para resolver
   (§B/C); alto impacto pausa para **confirmar** (fricção maior, sem atalho de
   "aprovar tudo", sem auto-avanço). Confundir = esconder risco.

## 7. Fluxo/fila anti-fadiga (real hoje × proposta)

### 7.1 Real [E]/[C]

- "Fila" hoje = conjunto de leases por `(raptor, tab, origin)` (+ pausa
  `PausedForHuman` daquele Raptor); mesma sessão/challenge → `busy`. Audit
  metadata-only triplo: `AuditRecord` do stream (`start|take_over|auth|
  resume_auth|auth_renewed|release|revoke|fail|expire|disconnect|
  auth_failed`), `EventLog` do flare, `VaultAuditRecord` por desfecho de fill.
- **Não existe:** fila UI unificada, priorização, agrupamento por processo,
  notificação com quiet-hours, aging de fila, campos `enqueued_at`/`wait_ms`
  (de fila)/`priority`/`group` no lease. Campos reais de `LeaseView`:
  `protocol, challenge_id, raptor_id, tab_id, origin, challenge_kind, state,
  created_unix, expires_unix, outcome?`. De `VaultAuditRecord`: evento fechado
  + ids Swarm/**hashes** + `reason` fechado.
- Nuances anti-falso-gap [E]: (a) `wait_ms` **existe**, mas é o orçamento de
  espera do probe de challenge (`OPENCODE_BROWSER_CHALLENGE_WAIT_MS`, default
  15 s) e `waitedMs` mede a espera do probe — **não** é aging da fila de
  intervenção; (b) `ResourceSnapshot.waiting` mede espera de semáforo do
  `PackLimits` (Raptors/contextos/CDP) — **não** é profundidade da fila humana;
  (c) tempo-na-fila e tempo-até-expirar são **deriváveis** de `created_unix`/
  `expires_unix` + relógio do cliente, mas nenhum agregado (`depth`,
  `wait_ms` de fila) é emitido hoje. UX-02 começa derivando, e só pede campo
  novo se a derivação não bastar.

### 7.2 Proposta [P] (vira UX-02; read-model sobre metadados existentes primeiro)

- **Ordem:** ativo primeiro (o que está `paused`/`human_active`); resto por
  urgência derivada: menor tempo-até-expirar primeiro; desempate por chegada
  (`created_unix`). Nunca reordenar silenciosamente um item que a pessoa já está
  vendo — reagrupar só na borda (novo item entra agrupado; item ativo não pula).
- **Agrupamento por processo:** itens do mesmo Raptor/Hunt colapsam num cartão
  ("2 coisas neste processo: 1 agora, 1 em seguida"); resolver o ativo promove
  o próximo **visivelmente** (sem auto-avanço silencioso além dessa promoção).
- **Anti-fadiga sem esconder crítico:** 1 notificação por rajada (resumo
  "N coisas esperando", não N alertas); quiet-hours são **agendamento de
  aviso**, nunca de expiração — item crítico por expiração próxima fura o
  silêncio 1 vez, com o motivo em template fechado; rate-limit de notificação
  com teto declarado. Risco simétrico registrado: resumir demais = perder
  prazo (lease expira em minutos); alertar demais = fadiga e clique automático.
  O equilíbrio é política do operador (§10), não default escondido no código.
- **Nunca:** auto-resolver CAPTCHA/segredo, aprovar por ausência de resposta,
  ou tratar `expired` como sucesso parcial. Expirou = sai do topo; se o job
  re-solicitar, entra como pedido novo.

## 8. Handoff e retorno (semântica real × expectativa a desenhar)

### 8.1 Real [C]

- **Perfis separados, nada migra:** aba Raptor (processo isolado, perfil
  próprio) × aba do browser principal do operador (extensão protocolo v3,
  ainda nomeada **"OpenCode Browse" 0.4.0** — rename pendente, C1) × aba
  **emprestada** (`lent` via extensão, pausa por `handoff` legado com mensagem
  na aba). Cookies/login de um mundo não aparecem no outro.
- **Takeover nativo:** `human_control request → take_over` (token OOB
  single-use, renovável se a pausa `Paused` ainda vive e o token venceu) →
  `human_active` → `release` → `verifying` → `resumed`. Irmãos seguem o tempo
  todo. Desconexão sem release: graça curta (5 s) → resume com ticket ou
  `failed/human_disconnected` + revogação. `PauseJournal` single-host persiste
  metadados mínimos para o reap pós-restart (lease vivo não é retomável sem a
  chave em memória — dizer isso, não esconder).
- **Gap C3:** redirect de "transmissão completa de todas as abas" para o browser
  principal **não existe**. O banner da ponte é spec de conceito: desabilitado
  com selo de gap ou omitido até decisão (§10). Takeover por aba/Raptor existe;
  "todas as abas" não.

### 8.2 Expectativa a desenhar [P] (vira UX-05)

Copy de expectativa em template fechado, antes de qualquer takeover:

- "Você vai assumir **só este processo**, na sua própria sessão. Nada do seu
  navegador principal muda, e o que você fizer aqui não volta para ele."
- "Se você fechar esta tela, o pedido continua esperando até {tempo} e depois
  expira — o trabalho não quebra; ele pede de novo se ainda precisar."
- "Ao devolver o controle, o trabalho continua do ponto exato em que parou."
  (só onde o lease o garante; no mundo `lent`/extensão, a frase é outra:
  "a aba volta para você" — nunca misturar os dois contratos na mesma copy.)
- Retorno = registro plain-language do audit fechado: quem/quando/qual
  desfecho (`resumed`, `failed`, `expired`, `vault.fill_*` com `reason`
  fechado), sem conteúdo. Divergência de contrato entre os dois mundos é
  exatamente a fricção do ponto crítico #1 — a UX deve nomeá-la, não removê-la
  por cosmética.

## 9. Fronteira de escala honesta

- **Copy obrigatória e não-escondível** (já fixada na research da ponte,
  herdada aqui): "Não recomendado para grandes automações — use apenas para
  supervisão pontual. O Rowser headless cuida da execução rápida em background."
  Escala = headless isolado em background; humano = exceção pontual. Supervisão
  contínua de dezenas de Raptors por transmissão é anti-padrão de produto
  (gargalo I/O, contaminação de estado, perda de isolamento —
  `RESEARCH-BRIDGE-ARCHITECTURE.md` §1).
- **Números reais vs mock** [E]: `PackLimits` default real = 16 Raptors /
  32 contextos / 128 CDP em voo, com `ResourceSnapshot {active, waiting, peak,
  max}` por recurso. Mock dos conceitos (C11/C12/C15): `64 isolated Raptors
  idle`, `0 Flares`, `65%`, `0m42s`, `● Pack ready · N slots` — **nenhum tem
  endpoint/telemetria hoje**. Regra: número só entra na tela quando houver
  medição metadata-only por trás; sem telemetria fake, sem contador decorativo.
- **Limites que a copy não pode esconder:** processo-por-Raptor (custo por
  processo), lease em memória + journal single-host, WS/JPEG sem TLS/WebRTC
  (loopback; WebRTC só com gatilho/ADR — H7-08), token sem painel (entrega OOB
  por gancho/webhook), sem auth/tenancy/billing (camada de produto/cloud
  privado, decisões do operador). Métricas futuras: só metadados (ids Swarm,
  contadores de estado, tempos) — nunca conteúdo/segredo/texto.

## 10. O que é valioso para as fases subsequentes (UX-01..07 [P] + não fazer)

Priorização para a camada de produto (Fase 7/H7-* + gates do operador);
nenhum item autoriza UI antes dos gates de produto/deploy, nem toca P6-03.

| ID | Item acionável [P] | Ancora em | Aceite-objetivo (futuro) |
|---|---|---|---|
| UX-01 | Vocabulário/templates leigos determinísticos (§5.1–5.3) PT-BR+EN, a partir de enums fechados; golden tests por estado/kind/desfecho | `LeaseState`/`RaptorState`/`HuntStatus`/`challenge_kind`/`VaultAuditEvent` | Nenhuma string de página/LLM no caminho; snapshot de template por estado |
| UX-02 | Fila anti-fadiga read-model: agrupar por processo, urgência por expiração derivada, 1 notificação/rajada, quiet-hours de aviso (não de expiração) | §7; `created_unix`/`expires_unix` existentes; campos novos (`priority`/`group`/`wait_ms` de fila) só se derivação não bastar | Sem campo novo primeiro; depois [P] |
| UX-03 | Política de alto impacto declarada (enum fechado Hunt/Pack ou allowlist por origem+ação) com gate Flare antes de submit/pagamento/mudança | §6; seam `act`/`check_lease` existente | Sem heurística de texto; sem JS arbitrário |
| UX-04 | Progressive disclosure + a11y + i18n: detalhes (ids/logs/motor) recolhidos; foco visível, alvos ≥44 px, `aria-live`, teclado, reduced-motion; PT-BR/EN por chave de template | H7-06; `PRODUCT-VISUAL.md` §6.6–6.7 | Checklist a11y; i18n por template, não por página |
| UX-05 | Handoff/retorno com expectativa nomeada (§8.2): perfis separados, C3 como gap rotulado, retomada determinística, registro plain-language do audit fechado | H7-03/H7-04/H7-15; `human_control` release→resumed | Copy distingue contrato Raptor × aba emprestada |
| UX-06 | Scale honesty/métricas reais: copy §9 obrigatória; slots/`PackLimits` de `ResourceSnapshot`; C11/C12/C15 só com telemetria metadata-only real | `PackLimits`/`ResourceSnapshot`; H7-05 | Zero número decorativo na tela |
| UX-07 | Determinismo/segurança de copy como gate transversal: lint/teste que falha se string de decisão vier de página/LLM livre, ou esconder origem/escopo/expiração/ref/B10 | §5 regra de ouro; `SECURITY.md` | Gate CI de copy antes de qualquer tela |

**Não fazer** (explícito): UI antes dos gates de produto/auth/deploy; LLM livre
(ou texto de página) gerando copy de decisão; Native Messaging sem
gatilho+ADR+bench; `//content`/Fase 6 sem P6-03; auto-click/auto-aprovação
em CAPTCHA, segredo ou alto impacto; esconder risco/expiração/ref `vault://`;
prometer `createBrowserContext`, redirect C3, telemetria C11/C12/C15 ou
"extensão Rowser" antes de existirem/decididos.

## 11. Gaps, riscos, decisões do operador, próximo passo

### Gaps/riscos

- **G-UX1 (maior):** alto impacto sem gate de negócio (§6) — mecanismo existe,
  semântica não. Risco de a UI futura "resolver" com heurística de texto.
- **G-UX2:** fila humana sem read-model (agrupar/priorizar/anti-fadiga) — hoje
  só leases individuais; fadiga × expiração é trade-off não decidido (§7).
- **G-UX3:** C3 (redirect todas-as-abas) e rename da extensão (C1) pendentes —
  banner não pode prometer destino inexistente.
- **G-UX4:** sem auth/tenancy/painel de token OOB, sem UI/SDK (H7-05/H7-06),
  journal single-host, chave/replay em memória — a camada de produto herda
  tudo isso; copy honesta (§9) é parte do desenho, não rodapé.
- **Risco de tradução:** template que simplifica demais esconde origem/escopo/
  expiração (decisão insegura); template frouxo demais reintroduz jargão.
  Mitigação: UX-01+UX-07 (fechado + golden tests), nunca-esconder da §5.4.
- Divergência documental registrada (§3, Fase 5): `ROADMAP.md` §12/`SECURITY.md`
  atrasados vs `VAULT-AUDIT.md` p5-wiring — corrigir é lane própria, não esta.

### Decisões do operador pendentes

1. C3: implementar redirect de transmissão completa ou aposentar o banner?
2. Política de alto impacto (§6.3): enum por Hunt/Pack × allowlist por origem?
3. Anti-fadiga: quiet-hours, teto de notificações e quem pode furar o silêncio?
4. Rename "extensão Rowser" (C1) e hostname/auth/tenancy da UI (C13)?
5. Números C11/C12/C15 viram telemetria real (UX-06) ou somem da copy?

### Próximo passo

Decidir os itens acima (começando por C3 e UX-03), depois prototipar a ponte
sobre `human_control`/`request_flare`/`vault_fill`/`vault_totp` já existentes
com os templates UX-01 — banner C3 só com destino real. Sem decisão, este
documento é a especificação (research) do workflow leigo, não uma promessa de UI.

## Referências

`RESEARCH-INTERVENTION-BRIDGE.md` (C1–C8, C3), `RESEARCH-BRIDGE-ARCHITECTURE.md`
(Native Messaging §4, handoff §6, observabilidade §7), `PRODUCT-VISUAL.md`
§1–§8 (C9–C15), `HUMAN-CONTROL.md` (§2 estados, §13 limites), `SECURITY.md`
(B10 §2/§8, vault §8.2), `CDP-LIMITS.md` (sem `createBrowserContext`),
`ROADMAP.md` §12 (pronto por fase), §14 (Fase 7/H7-*), §15 (produto),
`VAULT-AUDIT.md` (p5-wiring G1/G2 + residuais), `FLARE-AUDIT-TUNNEL.md` §8.
Código lido nesta lane: `rowser-stream/src/state.rs` (LeaseState/LeaseView/
AuditRecord), `rowser-raptor/src/state.rs`, `rowser-pack/src/{hunt,limits}.rs`,
`browse-page/src/challenge.rs` (kinds, `wait_ms()`, `waitedMs`, `origin_of`),
`browse-relay/src/{human_control,browser,serve,log,guardrails}.rs`,
`browse-script/src/host.rs` (`check_lease` aninhado), `rowser-vault/src/audit.rs`,
`public/manifest.json` (sem `nativeMessaging`; "OpenCode Browse" 0.4.0),
`browse-relay/tests/flare_acceptance.rs` (3 Raptors, Chrome real). Método:
nota do operador preservada (§1–§4) e cada afirmação verificada contra
`rowser-integration` @ `bfc1628` — divergências viram correção explícita (§2–§3), nunca edição silenciosa.
