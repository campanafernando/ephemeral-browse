# Rowser — Ponte de Intervenção Mínima (research visual, 2026-12-15)

> **Status:** pesquisa/crítica honesta sobre conceito visual fornecido pelo operador em
> 2026-12-15 (imagem gerada por Gemini **sem acesso ao repositório real**): tela web/desktop
> **"Ponte de Intervenção Mínima — Rowser v0.4.0"**. Não é UI implementada, não altera
> arquitetura/fases e não inventa primitivas. Wireframe vetorial derivado:
> [`assets/intervention-bridge-wireframe.svg`](assets/intervention-bridge-wireframe.svg).
> Relação com [`PRODUCT-VISUAL.md`](PRODUCT-VISUAL.md) (Intent Launch→Swarm→Packs = superfície
> de operação), [`HUMAN-CONTROL.md`](HUMAN-CONTROL.md) (controle humano nativo) e
> [`SECURITY.md`](SECURITY.md) (guardrails que esta tela deve respeitar). Todos os ids/handle
> da imagem (sessão, ctx, job, usuário, hash) foram substituídos por placeholders — nenhum
> dado real do operador aparece neste documento nem no wireframe.

## 1. O que a imagem mostra (fiel ao conceito recebido)

- **Header:** logo raptor + `rowser` / "Ponte de Intervenção Mínima · v0.4.0"; pills à direita:
  `● Motor Rowser: Ativo (Headless)`, `Sessão: ses_…`, `Fila CDP: 1 pendente`, chip de usuário,
  data.
- **Banner `Transmissão Completa & Visualização de Abas`:** texto "Quer ver e navegar por todas
  as abas abertas? Redirecione a transmissão completa para o seu navegador principal com a
  extensão Rowser." + botão `Redirecionar para meu Navegador Principal (com extensão Rowser)` +
  aviso "Não recomendado para grandes automações — use apenas para supervisão pontual. O Rowser
  headless cuida da execução rápida em background."
- **Card `Fila de Intervenção e Segredos por Processo`:** item ativo `AGUARDANDO VOCÊ · CAPTCHA
  Slider — Auth (ctx-exemplo-01)` / "Requisitei por: job-exemplo (11:21)" / instrução
  + slider puzzle + botões `Confirmar Solução` / `Ignorar / Pular`; item `Aprovação TOTP RFC 6238
  — OpenBao Vault (ctx-exemplo-02)` (`Na Fila (Próximo)` + `Aprovar`); item `Confirmação
  SecretValue — vault://app/exemplo` (`Aguardando` + `Revisar`). (Handles da imagem substituídos
  por placeholders — ver C6.)
- **Footer:** `Motor: ephemeral-browse (9 crates, browse-*) • scripts/browser-recover.sh PRONTO` /
  `Apenas ponte de CAPTCHAs e Segredos · Isolamento CDP preservado`.

## 2. Princípios de arquitetura (o que o conceito afirma — e que se preserva)

1. **Ponte enxuta, não console de operação.** A tela existe só para bloqueios humanos:
   CAPTCHA/desafio e aprovações de segredo/TOTP enfileirados pela automação. O resto da operação
   (intenção, swarm, packs) vive em [`PRODUCT-VISUAL.md`](PRODUCT-VISUAL.md). Nada aqui dispara
   automação nova, navega por URL crua ou roda script.
2. **Redirecionamento explícito e opcional.** Ver/navegar a transmissão completa é uma escolha
   deliberada do operador, com botão rotulado e aviso de escopo — nunca o caminho default.
3. **Aviso contra supervisão manual em grande escala.** "Não recomendado para grandes automações"
   é princípio de produto: o headless isolado executa em background; a intervenção humana é
   pontual (um desafio, uma aprovação), não direção contínua de dezenas de Raptors.
4. **Separação desktop × mobile.** Desktop/web é a superfície de supervisão (banner + fila
   completa); mobile é a fila rápida (aprovar/pular em um toque, sem banner de redirecionamento).
5. **Estados calmos.** Sem pendência, a tela deve dizer "nada esperando" e parar — sem urgência
   fabricada, sem contadores piscando. O foco é sempre a próxima ação do item ativo.

## 3. Correções explícitas — divergências da imagem vs. escopo real

A imagem foi gerada sem acesso ao repo; os itens abaixo corrigem cada aproximação. **Nada do que
a imagem rotula como existente deve ser lido como implementado além do que consta em
«Mapa conceito → primitivas reais» (§7).**

| # | Imagem afirma | Realidade no repo | Correção adotada neste research |
|---|---|---|---|
| C1 | "extensão Rowser" / "com extensão Rowser" (botão e banner) | A extensão Chrome atual é a do **protocolo v3** do `ephemeral-browse` (35 tools MCP default, flag OFF intacta); não houve rename para "extensão Rowser" | Tratar "extensão Rowser" como **nome proposto** (decisão de operador pendente, §9); no wireframe o rótulo do conceito é preservado, mas esta nota registra que hoje é a extensão protocolo v3 |
| C2 | "Fila CDP" / "Isolamento CDP preservado" / "BrowserContext" implícito | Relay/extensão **não** usa `Target.createBrowserContext` (retorna `-32000 Not allowed`); isolamento real é **processo-por-Raptor** ([`CDP-LIMITS.md`](CDP-LIMITS.md) §4) | "Fila CDP" é label do conceito; o mecanismo real é fila de **intervenções por Raptor/processo**, não por BrowserContext. Não prometer contexto isolado no relay |
| C3 | Botão "Redirecionar para meu Navegador Principal (com extensão Rowser)" | **Não implementado hoje (gap de produto).** O que existe: `human_control`/`rowser-stream` por Raptor/aba (WS/JPEG loopback, token out-of-band) e o browser do operador via extensão/painel. Não há redirect de "transmissão completa de todas as abas" para o navegador principal | Banner é **spec de conceito**: botão desabilitado/rotulado como futuro até decisão (§9). Não desenhar fluxo como se existisse |
| C4 | "9 crates, browse-*" | São mais crates e dois prefixos: `browse-*` (core/cdp/page/relay/script/capture/bidi/conformance) **+** `rowser-*` (flare/imprint/pack/raptor/stream/vault) | Footer corrigido: "crates `browse-*` + `rowser-*`" (contagem exata na §7) |
| C5 | `scripts/browser-recover.sh PRONTO` no footer do Rowser | Script de recuperação vive em `ephemeral-opencode` (orquestrador), não neste repo; aqui é referência externa | Citar como dependência do orquestrador, não como artefato do Rowser |
| C6 | `Sessão: ses_…`, ids de ctx/job/hash e chip de usuário da imagem | Handles/ids da imagem são ilustrativos da geração; nenhum é verificado (e nenhum foi copiado para cá) | **Placeholders apenas** (`ses_…`, `ctx-<processo>-01`, `job-exemplo`, ref `vault://<app>/<nome>`). Nunca copiar handle/id/e-mail reais para doc, wireframe, log ou relatório |
| C7 | Item TOTP com botão `Aprovar`; item SecretValue com `Revisar` (sugerindo ver o valor) | Aprovação **nunca** mostra código TOTP, seed ou valor do segredo na tela; `vault_totp` preenche cego e o código vive só em `SecretValue` zeroizado; uso **single-use** | Botões significam "autorizar o preenchimento cego", não "revelar". O item `Revisar` revisa **metadados** (ref `vault://…`, origem, destino), nunca o valor |
| C8 | Slider de CAPTCHA resolvido inline na página da ponte | Hoje CAPTCHA/Flare via `request_flare`/`human_control`/`handoff` com `GatedTab`; o takeover é por Raptor/aba via `rowser-stream`, não um widget embutido genérico | O slider no wireframe é **representação do desafio**, não widget implementado; a entrega real segue `HUMAN-CONTROL.md` (token out-of-band, lease, expiração) |

O que a imagem acerta e fica: versão **v0.4.0 real** (`rust/Cargo.toml`), taxonomia
`SecretValue`/TOTP RFC 6238 em `rowser-vault`/`vault_totp`, princípios da §2 e o layout
(header+pills → banner → fila → footer) reproduzido no wireframe.

## 4. Spec das zonas

### 4.1 Zona A — banner de redirecionamento (desktop)

- **Título:** `Transmissão Completa & Visualização de Abas`.
- **Corpo (1 frase):** convite explícito a ver/navegar todas as abas, condicionado à extensão.
- **Ação primária (única):** `Redirecionar para meu Navegador Principal (com extensão Rowser)` —
  hoje **gap C3**: renderizar desabilitada com selo "em breve/gap" ou omitir destino até a
  decisão de operador (§9). Nunca redirecionar automaticamente.
- **Aviso obrigatório (texto fixo, não escondível):** "Não recomendado para grandes automações —
  use apenas para supervisão pontual. O Rowser headless cuida da execução rápida em background."
- **Regra mobile:** banner some; supervisionar aba é abrir o Raptor específico (§6).

### 4.2 Zona B — fila de intervenção e segredos por processo (desktop + mobile)

Card único `Fila de Intervenção e Segredos por Processo`, itens empilhados por processo/Raptor,
**um ativo por vez** no topo:

1. **Item ativo — CAPTCHA/desafio:** selo `AGUARDANDO VOCÊ` + tipo/título + contexto do processo
   placeholder (`ctx-<processo>-01`); linha de proveniência "Requisitei por: `<job-exemplo>`
   (HH:MM)"; instrução curta do desafio; área do desafio (slider puzzle no conceito); ações
   `Confirmar Solução` (primária, laranja) / `Ignorar / Pular` (secundária).
2. **Item em espera — TOTP RFC 6238:** título + `vault://<app>/<nome>` (ref, nunca seed/código);
   selo `Na Fila (Próximo)`; ação `Aprovar` — autoriza preenchimento cego single-use via
   `vault_totp`; a tela **não** exibe código nem seed (C7).
3. **Item em espera — confirmação `SecretValue`:** título + ref `vault://…`; selo `Aguardando`;
   ação `Revisar` — abre **metadados** (ref, aplicação, destino/origem do pedido, expiração);
   confirmar dispara `vault_fill`/`fill_secret` cego. Valor nunca renderizado (C7, §8).

Ordenação: ativo primeiro; resto em ordem de chegada por processo. Resolver/pular o ativo
promove o próximo — sem auto-avanço silencioso além dessa promoção visível.

## 5. Estados

| Estado | Header/banner | Fila | Ação do operador |
|---|---|---|---|
| Vazio/calmo | Pills sem pendência; banner presente, calmo | "Nada aguardando você." (ilustração vazia, sem urgência) | Nenhuma — tela em repouso |
| 1 ativo | Pill `Fila …: 1 pendente` | Item ativo com instrução + ações primária/secundária | Confirmar ou ignorar/pular |
| Múltiplos na fila | Pill com contagem `N pendentes` | Ativo no topo; demais com selo `Na Fila (Próximo)`/`Aguardando` + ação adiada (`Aprovar`/`Revisar` visíveis mas não primárias) | Atender o ativo; próximo assume ao concluir |
| Processando | — | Ativo vira estado transitório ("Aplicando…"), ações desabilitadas (anti duplo-clique/single-use) | Aguardar; sem cancelar no meio |
| Expirou | — | Item marcado expirado (lease/desafio vencido), sai do topo, volta à fila como novo pedido se o job re-solicitar | Re-solicitar via job; nunca "reativar" token vencido |
| Erro | — | Mensagem genérica sem valores (erro de preenchimento/lease); metadados ok, segredo intocado | Tentar de novo pelos metadados ou pular; log só metadados |

Transições proibidas: revelar valor para "conferir" (C7); confirmar item não-ativo por atalho;
pular sem registro (§8); tratar expiração como sucesso parcial.

## 6. Desktop vs. mobile

| Aspecto | Desktop/web (wireframe principal) | Mobile (fila rápida) |
|---|---|---|
| Objetivo | Supervisão pontual + fila completa | Só destravar a automação |
| Zonas | Header+pills, banner Zona A, fila Zona B, footer | Header compacto (motor + pendências), fila Zona B, sem banner |
| Item ativo | Instrução + desafio + 2 ações | Mesmo item, ações em botões grandes de um toque |
| Segredos | `Aprovar`/`Revisar` sobre metadados/ref | Idem — nunca valor/código/seed na tela pequena |
| Ver abas | Botão de redirecionamento (gap C3) | Abrir Raptor específico via `human_control` (loopback/OOB) |

## 7. Mapa conceito → primitivas reais + gaps

Crates reais hoje (14): `browse-bidi`, `browse-capture`, `browse-cdp`, `browse-conformance`,
`browse-core`, `browse-page`, `browse-relay`, `browse-script`, `rowser-flare`, `rowser-imprint`,
`rowser-pack`, `rowser-raptor`, `rowser-stream`, `rowser-vault`. Versão do workspace: **0.4.0**.

| Conceito na imagem | Primitiva real | Estado |
|---|---|---|
| Motor Rowser ativo (headless) | Raptors isolados por processo (`browse-cdp`/`rowser-raptor`, `spawn_raptor`) | Existe |
| Fila por processo | Fila **de intervenções** (lease `human_control`, `request_flare`, pedidos `vault_fill`/`vault_totp`); "CDP/BrowserContext" é aproximação (C2) | Parcial — fila UI é conceito |
| CAPTCHA Slider / desafio | `request_flare` (pausa via `handoff`, token interno `rowser-flare`), `human_control` takeover + `GatedTab` | Existe (por aba/Raptor; §13 de `HUMAN-CONTROL.md`: gate `protocol_send` cru pendente) |
| Aprovação TOTP RFC 6238 (OpenBao) | `vault_totp` em `browse-page` + `rowser-vault` (`SecretValue` zeroizado, código nunca no output, janela 30 s, **single-use**) | Existe |
| Confirmação SecretValue | `vault_fill` delega `fill_secret` (resolução cega, ref `vault://…`) | Existe |
| Token do takeover | Entrega **out-of-band** (`take_pending_token`/webhook), nunca em output/audit/erro/log | Existe (sem painel — gap conhecido §9) |
| Transmissão completa → navegador principal | — | **Gap C3**: hoje `rowser-stream` é por Raptor/aba (WS/JPEG loopback); browser do operador via extensão protocolo v3/painel |
| Auditoria da fila | Audit **metadata-only** (challenge_id, estado, origem, expiração; sem token/segredo) | Existe no `human_control status` |
| Senha revelada (B10) | Guardrail B10 bloqueia snapshot/eval/pdf/HAR/screenshot com campo revelado | Existe; a ponte nunca deve exibir campo em texto claro e nunca capturar nesse estado (§8) |
| `scripts/browser-recover.sh` | Artefato do orquestrador `ephemeral-opencode`, fora deste repo | Referência externa (C5) |

## 8. Guardrails de segurança/PII (invioláveis para qualquer implementação futura)

- **Nunca na tela:** valor de segredo, seed TOTP, código TOTP, token de takeover, senha em texto
  claro. Só ref `vault://<app>/<nome>` e metadados (§5). O wireframe usa placeholders (C6).
- **B10:** com campo de senha revelado, nenhum snapshot/screenshot/recording/HAR/eval da aba —
  voltar ao mascarado antes de qualquer captura.
- **Token out-of-band:** ações de `Confirmar`/`Aprovar` autorizam; o token em si nunca aparece
  em output, audit, erro, log ou DOM da ponte.
- **Audit metadata-only:** registrar challenge/processo/ref/estado/tempo — nunca conteúdo.
- **Single-use:** aprovações e códigos TOTP valem uma vez; expirou = novo pedido pela automação.
- **Sem PII em assets:** nenhum handle, e-mail, session id ou hash real em doc/wireframe/commit.
- **Isolamento honesto:** prometer processo-por-Raptor e lease por aba; **não** prometer
  `createBrowserContext` no relay/extensão (C2, [`CDP-LIMITS.md`](CDP-LIMITS.md)).

## 9. Decisões de operador pendentes

1. **Rename da extensão** para "extensão Rowser" (hoje protocolo v3) — C1.
2. **Redirect de transmissão completa** para o navegador principal: implementar, ou aposentar o
   banner e manter só takeover por Raptor? — C3 (maior gap do conceito).
3. **Tabs viewer** de todas as abas em uma superfície só (escopo/auth/streaming) — não existe;
   `rowser-stream` é por aba/Raptor, loopback, sem TLS/WebRTC.
4. **Auth da ponte** (quem aprova em nome de qual operador) e **entrega do token out-of-band com
   painel** (hoje gancho interno/webhook).
5. **Fila persistente** vs. estado em memória (hoje lease em memória) e retenção de audit.

## 10. Relação com os demais conceitos

- [`PRODUCT-VISUAL.md`](PRODUCT-VISUAL.md): Intent Launch→Parallel Swarm→Automated Packs é a
  **superfície de operação** (para onde vou). Esta ponte é a **superfície de intervenção**
  (Human Relay): para quando a automação para e precisa de mim. As duas se complementam; nenhuma
  substitui a outra, e o banner de redirecionamento **não** é atalho para o swarm.
- [`HUMAN-CONTROL.md`](HUMAN-CONTROL.md): contrato real do takeover (lease, `GatedTab`, token
  OOB, pixel-crop, limites §13). A Zona B é a casca humana desse contrato; o slider do conceito
  não dispensa o lease/expiração reais.
- [`SECURITY.md`](SECURITY.md): fonte dos guardrails da §8 (B10, single-use, metadata-only,
  segredo nunca no output). Divergência imagem↔repo resolve-se sempre a favor de `SECURITY.md`.

## 11. Próximo passo

Decidir os itens da §9 (começando pelo gap C3: existe ou não o redirecionamento de transmissão
completa?), depois prototipar a Zona B sobre `human_control`/`request_flare`/`vault_fill`/
`vault_totp` já existentes — banner da Zona A só entra com o destino real definido. Sem decisão,
este documento + wireframe são a especificação (research), não uma promessa de UI.

## Referências

`PRODUCT-VISUAL.md`, `HUMAN-CONTROL.md`, `SECURITY.md`, `CDP-LIMITS.md`, `INTEGRATION.md`,
`VAULT-AUDIT.md` (nesta pasta); wireframe [`assets/intervention-bridge-wireframe.svg`](assets/intervention-bridge-wireframe.svg).
Método: imagem do operador (gerada sem repo) lida contra crates/tools reais do worktree
(`browse-relay` tools + `vault_totp`, `rowser-vault`, `rowser-stream`, `rowser-flare`) — ver §7.
