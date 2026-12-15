# Rowser — Rust + LLMs/agentes/browser: type-safety, streaming MCP/SSE, tokens exatos, isolamento de credenciais

> **Consolidação `research2-docs` (2026-12-15).** Cópia/adaptação integral da nota da research lane `rust-llm-agents-research` (`rust-llm-agents-research.md`, 445 linhas + report irmão), preservando fontes/URLs/datas, matriz/scorecard, cruzamento Rowser/FEFO/fases 0–6, opencode/Claude/Codex, MCP/`rmcp`/`rust-mcp-sdk`, schemas estruturados, tokenizers, gateway/redação, Candle/mistral.rs, recomendações P0/P1/P2/gatilhos e riscos. Backlog executável: [`RESEARCH-ACTIONS.md`](RESEARCH-ACTIONS.md) §7 (IDs `LA-*`, spikes S1–S7); síntese: [`RESEARCH-SYNTHESIS.md`](RESEARCH-SYNTHESIS.md) §1A. Nenhum spike/bench foi rodado nesta consolidação; nenhum item LA-* está aplicado.

> Lane de research, 2026-12-15. Somente pesquisa/documentação: nenhum repo, vault, código,
> browser vivo, relay, OpenBao, painel ou `opencode.json` foi tocado; nenhum browser MCP foi usado.
> Marcadores: **[E]** evidência externa lida nesta lane (URL/data na §7) · **[C]** código/doc local
> verificado · **[P]** proposta/julgamento desta nota. Benchmark de terceiro é atribuído e **não**
> reproduzido; nenhuma feature/versão foi inventada — o que não deu para verificar em fonte primária
> está marcado como limitação (§6/§7).

## 1. Sumário executivo e critérios

### 1.1 Conclusão em 8 linhas

1. **Manter o MCP server próprio do Rowser** (`ephemeral-browse mcp` / `rowser mcp`), stdio,
   compatível com as duas eras do protocolo (`2025-11-25`…`2024-11-05` via `initialize` e
   `2026-07-28` via `server/discover` + `_meta` por request) **[C]** (`browse/src/mcp.rs:1-11,24-38`).
   Ele já é a superfície única que serve opencode, Claude Code, Codex e outros clientes **[C]**
   (`browse/src/agents.rs:1-3,180-184`: instalador conhece opencode/claude/codex/cursor/vscode/windsurf).
2. **O gap real não é “adotar um framework de agentes”**: é (a) schema tipado de compilação
   (hoje `json!` manual + validador subset em `browse-core`), (b) `outputSchema` ausente em tools-chave
   (`ax_snapshot`, `human_control`, `vault_fill` = `None` **[C]**), (c) budget de tokens
   heurístico `chars/4` sem tokenizer real **[C]**, (d) nenhum transporte HTTP/OAuth remoto **[C]**.
3. **`rmcp` 3.14.0 (oficial, Apache-2.0) é a referência de spike** para gerar `inputSchema`/
   `outputSchema` a partir de structs (`serde` + `schemars`) e para um futuro Streamable HTTP **[E]**;
   **não** é troca do server atual sem paridade medida (skills SEP-2640, surfaces, relay headers).
4. **`rust-mcp-sdk` 2.1.1 (MIT)** é o concorrente direto: MCP `2026-07-28` stateless, Axum/Actix,
   stdio + Streamable HTTP + SSE compat, OAuth server/cliente declarados **[E-declarado pelo projeto]**.
   Vale spike comparativo; risco é trocar um server que já fala as duas eras por outro que só fala a nova.
5. **Rig (MIT, pré-1.0)** resolve “agente Rust multi-provider com tools tipadas/streaming” para quem
   **escreve o loop do agente**; o Rowser não escreve esse loop — quem orquestra é opencode 2.5.1
   (premissa do brief) + FEFO/subagents. Rig entra como harness de teste/spike de cliente, não como base **[P]**.
6. **Structured outputs**: `rstructor` 0.6.0 (MIT) gera schema de structs, valida e faz retry com
   re-ask em OpenAI/Anthropic/Gemini/Grok **[E]**; `schemars` 1.2.3 só **gera** schema, não valida **[E]**.
   No Rowser isso serve para contrato MCP (struct→schema) e para respostas estruturadas de agentes,
   nunca para deixar a página gerar comando.
7. **Tokens exatos**: `tokenizers` HF (crate Rust é a implementação de referência; 1.0.0-rc.5 lida **[E]**)
   para modelos HF/genéricos e `tiktoken-rs` 0.5.9 (MIT) para OpenAI (`cl100k_base`/`o200k_base`) **[E]**.
   Trocar `chars/4` por contagem real por modelo-alvo é P1 medido por bench, não troca silenciosa (§3.4).
8. **Gateway de LLM (LangDB→vLLora, ELv2 no componente principal) não entra agora** **[E]**: licença
   source-available muda o modelo Apache-2.0/MIT do Rowser, e a necessidade real (multi-provider +
   redação) ainda não existe no desenho — o opencode já é o cliente e o relay já faz scrub/registry **[C]**.
   Candle/mistral.rs: **fora do browser**; só spike offline de inferência local se houver caso real (§2.4).

### 1.2 Critérios/princípios (pesos qualitativos [P])

| Critério | O que “bom” significa para o Rowser |
|---|---|
| Type-safety em compilação | `struct` Rust → JSON Schema (`schemars`/`rmcp`/`rstructor`); erro de forma vira erro de compilação ou de validação tipada, não string solta. Input **e** output. |
| Streaming de baixa latência + backpressure | SSE/MCP progress com canal limitado, `Lagged`/drop contado, timeout e cancelamento; nunca `unbounded` em borda de browser (já decidido: `stream-research.md`, RA-STREAM-*). |
| Token budget exato | Contagem pelo tokenizer do modelo-alvo, cacheável, com erro medido vs `chars/4`; budget de AX/snapshot/percepção explícito. |
| Isolamento de credenciais/PII | Valor de provedor e segredo do operador **nunca** no browser, na página, no contexto do LLM nem em log; só ref `vault://`, capability e scrub na camada de transporte (relay/gateway). |
| Baixo lock-in / compat. | Um contrato MCP estável serve opencode + Claude + Codex; stdio local primeiro, HTTP remoto só com OAuth; nada de SDK proprietário como único caminho. |
| Manutenibilidade/custo | Dependência nova só com bench ou caso concreto (regra RA-PERF: ≥1,3× ou cópia eliminada; aqui: paridade de protocolo medida). |
| FEFO | Contexto mínimo, evidência `path:line`, grafo/vault, handoff determinístico, paralelismo de subagents, superfícies sem duplicar (§3.6). |

## 2. Análise por categoria/ferramenta

### 2.1 Frameworks de orquestração/agentes: Rig, Swarms RS, `llm`

**Rig (`0xPlaygrounds/rig`) [E].** Biblioteca Rust para escrever agentes LLM + um coding agent de
terminal construído sobre ela. README lido nesta lane: interface única sobre “mais de 20 provedores”,
tool como função Rust plain (`#[rig::rig_tool]`), troca de provedor mudando a linha do modelo
(OpenAI/Anthropic/etc.), streaming multi-turno, hooks tipados, OpenTelemetry GenAI, `rig-core`/
`rig-agent` compilam para WASM. Licença **MIT**. Estado: “Rig is pre-1.0, so releases break APIs”
(precisa changelog/migration notes) **[E]**. Versão: a doc de instalação cita `rig = "0.44.0"` e a
página do crates.io cita exemplo `0.47.0` **[E]** — divergência não resolvida em fonte primária nesta
lane (§6); tratar como **0.44–0.47, pré-1.0**. O que resolve: quem precisa **ser** o loop do agente
(prompt → tool calls → streaming → multi-turno) em Rust. O que não resolve para o Rowser: o Rowser é
**ferramenta** (MCP server), não o agente; adotar Rig trocaria opencode 2.5.1 por um harness novo,
duplicaria subagents/plugins/hooks do FEFO e ainda pagaria API pré-1.0. Uso honesto: spike de
**cliente** MCP/Rig para testar as tools do Rowser fora do opencode, e referência de tool-calling tipado.

**Swarms RS (`The-Swarm-Corporation/swarms-rs`) [E].** Framework multi-agente Rust; crates.io lista
`swarms-rs 0.1.5` e o site do projeto declara 0.3.0, Apache-2.0, com claims de startup/memória vs
Swarms Python/LangGraph/CrewAI (benchmark do fornecedor, **não reproduzido**) **[E-declarado]**.
Mesma objeção do Rig, agravada: versão baixa e claims não verificáveis aqui; tratar como watchlist,
não dependência. **LLM Chain / crate `llm` [E-parcial]:** o crates.io descreve “multiple LLM backends
in a single project: API and builder style”; versão/manutenção/licença **não** foram confirmadas em
fonte primária nesta lane (§6) — não recomendar sem leitura do repo. Conclusão da categoria: nenhum
framework de agentes substitui a dupla opencode (loop) + FEFO (orquestração de lanes/handoff) **[P]**.

### 2.2 MCP Rust: `rmcp` (oficial) vs `rust-mcp-sdk`

**Protocolo em 2026 [E].** MCP `2026-07-28` torna o núcleo **stateless**: sem `initialize` obrigatório,
cada request carrega versão/cliente/capabilities em `_meta`, há `server/discover`, headers
`Mcp-Method`/`Mcp-Name` no Streamable HTTP, JSON Schema 2020-12 completo para tools e
`structuredContent` sem restrição de tipo raiz; Streamable HTTP deixa de ter sessão (`Mcp-Session-Id`)
e GET/DELETE dedicados. OAuth foi se alinhando a OAuth 2.1/OIDC (discovery de recurso protegido,
audiência). Fontes: blog oficial do RC/2026-07-28 e AWS AgentCore (secundária técnica) (§7).

**`rmcp` 3.14.0 — SDK oficial [E primária].** `Cargo.toml` do workspace lido: versão **3.14.0**,
edition 2024, `rust-version = "1.88"`, licença **Apache-2.0**, deps `tokio`, `serde`, `schemars "1.0"`
(opcional por feature), `reqwest 0.13` (feature), `sse-stream 0.2.4`. README: implementa MCP
`2026-07-28` compatível com `2025-11-25` e anteriores; macros `#[tool]`/`#[tool_router]`/
`#[tool_handler]` geram `inputSchema`/`outputSchema` dos campos de `T` (`Deserialize + JsonSchema`);
resources/prompts tipados; transports stdio e Streamable HTTP (cliente e servidor, sessões opcionais);
features `auth`/`auth-client-credentials-jwt`/`auth-enterprise-managed`; dois erros bem separados:
tool-level (`CallToolResult::error`, visível ao usuário) vs protocol-level (`McpError`, opaco) **[E]**.
Sampling/roots/logging aparecem como **deprecated (SEP-2577)** no README **[E]** — não construir sobre eles.

**`rust-mcp-sdk` 2.1.1 [E via crates.io/docs.rs].** MIT, MSRV 1.89, publicado 2026-12-14; 2.x = MCP
`2026-07-28` stateless, 1.x LTS = `2025-11-25`. Declara: stdio + Streamable HTTP + SSE compatível,
Axum (`rust-mcp-axum` 2.0.3) e Actix/BYO, OAuth para servidor (RemoteAuthProvider/OAuthProxy,
verificação JWKS/introspection) e para cliente (discovery, CIMD, PKCE, refresh), observer de
telemetria, health checks, DNS-rebinding protection, “Tier 1 / 100% conformance” segundo o próprio
projeto (claim do fornecedor, não medido aqui) **[E-declarado]**. Downloads recentes altos no
crates.io **[E]**. Risco: maturidade de API também rápida (0.8→2.1 em 2026) e **stateless-only no 2.x**
— para o parque atual de clientes (linha 1.x), o 1.x LTS é a linha compatível.

| Eixo | `rmcp` 3.14.0 [E] | `rust-mcp-sdk` 2.1.1 [E] | Rowser hoje [C] |
|---|---|---|---|
| Governança/licença | oficial MCP · Apache-2.0 | comunidade · MIT | próprio · MIT (fork) |
| Protocolo | 2026-07-28 + compat. 2025-11-25− | 2.x só 2026-07-28; 1.x LTS 2025-11-25 | **as duas eras** + skills SEP-2640 |
| Transporte | stdio, Streamable HTTP cli/srv | stdio, Streamable HTTP, SSE compat | **só stdio** → relay |
| HTTP framework | tower/hyper próprios | Axum/Actix acopláveis | nenhum (relay interno) |
| OAuth | features `auth*` (cliente/servidor) | server+client completos declarados | nenhum (confiança local) |
| Schema | `schemars` derive em macros | schema objects tipados da SDK | `json!` manual + helper loose |
| Custo de troca | reescrever server mantendo relay | idem + escolher Axum | zero (já funciona) |

### 2.3 Structured outputs/validação: `rstructor`, `schemars`, SSE

**`schemars` 1.2.3 [E]** gera JSON Schema de tipos Rust (`#[derive(JsonSchema)]`, compatível com serde).
É **geração**, não validação: precisa parear com `serde` (desserialização tipada) e, quando o schema
vem de fora (do cliente), com um validador JSON Schema. Aviso do próprio crate: a estrutura exata do
schema **pode mudar entre versões sem ser breaking change** **[E]** — ou seja, snapshot de schema em
teste é pinagem deliberada, não contrato eterno.

**`rstructor` 0.6.0 [E]** (MIT, 2026-08-05): derive `Instructor` gera schema, prompt, parse e
**retry com re-ask** (default 3 retries/4 tentativas, configurável) para OpenAI, Anthropic, Gemini e
Grok em uma API; validações custom via `#[llm(validate = "...")]`; features opt-in `streaming`,
`tools`, `schemars` (adaptador para tipos que já derivam `JsonSchema`), `mock` (replay offline).
Build só-schema (`default-features = false, features = ["derive"]`) dispensa rede/`reqwest` **[E]**.
Limite honesto: é uma crate de **um autor**, downloads pequenos (12,7 mil totais) **[E]** — boa para
spike/harness, não para fundação sem ADR. Suporte de structured output **do provedor** varia
(OpenAI/Gemini nativos vs Anthropic via tool/schema): a crate abstrai, mas o aceite deve ser medido
por provedor (§5), nunca presumido **[P]**.

**SSE/tooling [E].** `eventsource-stream` é bloco básico de parsing SSE sobre stream de bytes;
`reqwest-eventsource` 0.4.0 é wrapper EventSource sobre reqwest. O próprio `rmcp` depende de
`sse-stream 0.2.4` para o cliente Streamable HTTP **[E]**. Lição para o Rowser: se um dia houver
cliente HTTP/SSE, reusar parser pronto com timeout/backpressure; não escrever parser SSE à mão.
Provedores LLM expõem streaming SSE (OpenAI-compatible) ou WS/SSE próprios (Anthropic/Gemini) — o
ponto comum é: stream incremental de deltas, `: ping`/keepalive, e erro no meio do stream; tratar
chunk parcial como **dado não confiável** até o fechamento validar (§3.5).

### 2.4 Inferência local e tokenização: Candle, mistral.rs, tokenizers/tiktoken-rs

**Candle [E]** (HF; README lido): framework ML Rust minimalista, CPU/CUDA (NCCL multi-GPU)/Metal via
kernels/MKL/Accelerate e **WASM** (demos no browser), formatos safetensors/ggml/quantizado estilo
llama.cpp, modelos LLaMA/Mistral/Qwen/Gemma/Phi… nos exemplos. Licença dual MIT/Apache (badges/licenças
no repo; um badge do README aponta para o repo errado — conferir `LICENSE-MIT`/`LICENSE-APACHE` na
versão pinada) **[E]**. É engine de inferência/tensor, **não** serving pronto nem agente.

**mistral.rs / `mistralrs` [E-secundária]:** engine de inferência LLM em Rust (CUDA/Metal/CPU),
crate `mistralrs` (0.7.0 anunciado no fim de 2025; listagens secundárias citam 0.8.1 em 2026) **[E]**,
licença MIT declarada no crates.io **[E]**. Mais próximo de “servir modelo local com API”, ainda
assim é servidor de inferência, não parte do browser.

**Tokenização [E].** HF `tokenizers`: o crate Rust é a implementação de referência; o README atual
declara **1.0.0-rc.5** e avisa que o v1.0 “does not ship every feature of 0.23 yet” — pinagem importa;
a arquitetura nova separa `tk-encode` (inferência) de `tk-train` (treino = batch, fora do caminho
quente), com gramáticas byte-exact para gpt2/cl100k/o200k/tekken/deepseek/kimi-k2 **[E]**.
`tiktoken-rs` 0.5.9 (MIT): só modelos OpenAI (`o200k_base().encode_with_special_tokens(...)`); o
próprio README manda usar HF `tokenizers` para Llama/Gemini/Mistral etc. **[E]**.

Custos honestos **[P]**: tokenizer exato exige (i) escolher o modelo-alvo (qual é, afinal, “o” token
do opencode multi-modelo?), (ii) carregar vocab/`tokenizer.json` certo — artefato externo versionado,
(iii) cache por modelo. Contar token de **saída** do Rowser (AX/snapshot) serve ao budget de contexto
do agente; contar **prompt** inteiro é do cliente (opencode), não do browser. Inferência local
(Candle/mistral.rs) só se justificar se houver caso offline/edge real (classificar página sem rede,
resumir AX localmente) — caso contrário é dependência pesada (CUDA/Metal/WASM, pesos GB) no lugar
errado: o browser não deve virar servidor de modelo (§4-P2).

### 2.5 Gateway/proxy LLM: LangDB AI Gateway → vLLora

**Fato verificado [E]:** `github.com/langdb/ai-gateway` hoje redireciona para `vllora/vllora`
(“Previously known as langdb/ai-gateway until Oct 2025”, via histórico do repo). O README atual do
vLLora descreve **observabilidade/tracing em tempo real** de agentes (OpenAI-compatible em
`:9090`, UI em `:9091`), suporte MCP como **cliente** (HTTP/SSE) e exemplo Rust de streaming;
licença **Elastic License 2.0 (ELv2)** no componente principal, Apache-2.0 no pacote interno `llm`,
Distri (ELv2) como componente opcional baixado em runtime **[E primária]**. A documentação hospedada
do LangDB (produto, não o repo OSS) declara routing com fallback/latência/percentual/script, cache
semântico, virtual keys, rate-limit/custo e guardrails com detecção de PII/prompt-injection —
atribuído aqui como **[E-secundária/documentação hospedada]**, com o alerta de fonte secundária
consultada: guardrails/custo são recursos de planos pagos no produto hospedado **[E-sec.]**.
O crate antigo `langdb_core 0.3.2` está parado desde 2025-09 **[E]**.

Leitura para o Rowser **[P]**: (a) **ELv2 não é OSI open-source** e restringe oferecer como serviço
gerenciado — colide com “Apache-2.0/MIT engine + cloud proprietário” se for embutido no produto
público; (b) cache semântico de prompt é incompatível com o modelo de segredos do Rowser (prompt pode
conter dado de página não confiável; cachear resposta por similaridade vaza contexto entre sessões);
(c) o que o Rowser precisa (redação PII/segredo, auditoria metadata-only) **já existe na camada certa**:
registry anti-egresso + scrub pós-chamada do relay **[C]** (`SECURITY.md` §2). Gateway só reabre com
gatilho: multi-provider real fora do opencode + teste de redação (§5-S6).

### 2.6 Scorecard consolidado (julgamento [P] sobre [E]/[C])

Escala 0–5 (5 = forte para o Rowser). “Overhead” 5 = leve.

| Ferramenta | Maturid. | Type-safety | Streaming | MCP/SSE | Auth | Extensib. | Leveza | Licença* |
|---|---:|---:|---:|---:|---:|---:|---:|---|
| MCP server próprio (atual) | 4 | 2 | 3 | 4 | 1 | 5 | 5 | MIT |
| `rmcp` 3.14.0 | 5 | 5 | 4 | 5 | 4 | 4 | 3 | Apache-2.0 |
| `rust-mcp-sdk` 2.1.1 | 3 | 4 | 4 | 5 | 5 | 4 | 3 | MIT |
| Rig | 3 | 5 | 5 | 2 | 2 | 4 | 2 | MIT |
| Swarms RS / `llm` | 1 | 2 | 2 | 0 | 0 | 3 | 2 | Apache-2.0† |
| `rstructor` 0.6.0 | 2 | 5 | 3 | 0 | 1 | 3 | 4 | MIT |
| `schemars` 1.2.3 | 5 | 5‡ | 0 | 0 | 0 | 5 | 5 | MIT/Apache‡ |
| HF `tokenizers` ρ | 4 | 3 | 1 | 0 | 0 | 4 | 3 | Apache-2.0 |
| `tiktoken-rs` 0.5.9 | 4 | 3 | 1 | 0 | 0 | 2 | 4 | MIT |
| Candle | 4 | 1 | 2 | 0 | 0 | 2 | 1 | MIT/Apache |
| mistral.rs | 3 | 1 | 3 | 0 | 0 | 2 | 1 | MIT |
| LangDB→vLLora | 3 | 1 | 4 | 3§ | 3 | 3 | 3 | **ELv2**¶ |

\* licença da versão lida. ρ crate em transição 0.23→1.0-rc. ‡ gera schema; validação é do par
serde/validador. † swarms-rs Apache-2.0 declarado; `llm` não verificado. § MCP como cliente, não
federação de servers. ¶ inner `llm` Apache-2.0; principal ELv2 (source-available, não OSI).

## 3. Cruzamento com Rowser/FEFO/fases 0–6 e integração multi-agente

### 3.1 Superfície MCP atual [C] — o que existe (medido no código)

- **Transporte**: stdio newline-delimited JSON-RPC 2.0; o processo `browse mcp` só encaminha ao relay
  (`browse/src/mcp.rs:1-11`). **Não há** servidor Streamable HTTP/SSE no Rowser hoje.
- **Duas eras**: `initialize` negocia `2025-11-25`/`2025-06-18`/`2025-03-26`/`2024-11-05`; cliente
  `2026-07-28` usa `server/discover` + `_meta` por request (`resultType`, `ttlMs`, `cacheScope`)
  (`mcp.rs:24-38,129-230`). Skills SEP-2640: cliente que declara a extensão recebe instructions como
  skill (`skill://browse/SKILL.md` via resources/skills), os outros recebem `instructions` **[C]**.
  `prompts/list` responde vazio; resources só serve a skill.
- **Surfaces**: `surface.rs` decide por cliente/env: `plain` (tudo menos `execute` — opencode),
  `execute` (lista fixa: `execute,status,tabs,lease,job_status,job_cancel` — demais clientes),
  `all` (CLI) **[C]**(`surface.rs:12-57`, testes `:90-118`: claude-code→Execute, codex pode pedir plain).
  `OPENCODE_BROWSER_TOOLS` no relay vence o `--tools` do cliente.
- **Contagens**: default **35 tools Labs-off / 36 registradas** (protocolo v3 intacto); com
  `OPENCODE_BROWSER_ROWSER_TOOLS=1`: **47 registradas / 46 Labs-off** (11 tools Rowser: 10 do relay +
  `vault_totp`), **derivado de leitura de código, não medido via listagem MCP real** **[C]**
  (`docs/rowser/MCP.md:8-13,110-143`; vault `state-2026-12-15`).
- **Schemas**: `ToolSpec{name,description,inputSchema,outputSchema?}` **[C]**(`browse-core/src/lib.rs:810-825`);
  helper `output_schema(props,required)` é deliberadamente frouxo (“results may carry more keys”)
  e `schema_mismatch` valida só o subset (`type/properties/required/items`) **[C]**(`lib.rs:548-562`).
  Resultado: `content` + `isError` + `structuredContent` quando há `outputSchema` **[C]**(`lib.rs:791-808`).
  Gaps concretos: `ax_snapshot` `output_schema: None` (`rowse.rs:837`), `vault_fill` `None` (`:3085`),
  `human_control` `None` (`human_control.rs:399`); `act` (`rowse.rs:2001`) e `hunt` (`:3837`) **têm**.
- **Sessão/lease**: session id do opencode vem de `_meta["ai.opencode/sessionID"]`, validado
  (`[A-Za-z0-9._:-]{1,256}`), nunca logado, nunca em `tools/list` **[C]**(`lib.rs:837-852`; `mcp.rs:127-128,239-243`);
  lease por aba com fencing é opt-in (`OPENCODE_BROWSER_LEASE_ENFORCE=write|all`) **[C]**(SECURITY §1).
- **Instalador multi-agente**: `agents.rs` já escreve a entrada MCP do Rowser nas configs de
  opencode, Claude (`~/.claude.json`/`.claude`), Codex (`~/.codex/config.toml`, TOML), Cursor, VS Code,
  Windsurf, Kilo etc., preservando chaves alheias **[C]**(`agents.rs:180-193,361,744-759,985-1000`).
  Ou seja: a “mega-integração” de **descoberta/registro** já existe via MCP stdio; o que falta é
  transporte remoto autenticado e contrato tipado uniforme (§3.2).

### 3.2 Expor Rowser a opencode/Claude/Codex com contrato estável [P, sobre C/E]

Uma única superfície, três clientes, zero SDK por cliente:

| Decisão | Recomendação |
|---|---|
| Transporte local (hoje) | **stdio** — é o que os três clientes consomem igual; manter como caminho P0. |
| Transporte remoto (futuro) | **Streamable HTTP stateless (2026-07-28)** atrás de OAuth 2.1 resource-server (audiência = recurso Rowser, `iss` estrito), só quando houver cliente fora da máquina; **não** SSE legado puro. Spike com `rmcp` ou `rust-mcp-sdk` (§5-S1). |
| Tools vs resources/prompts | Tools para ação; **resources** só para leitura estável (skill já é o precedente); **prompts** continuar vazio até haver template versionado — prompt de servidor é superfície de prompt-injection se a página o alimentar. |
| `inputSchema` | Gerar de structs (`serde`+`schemars`) nas tools novas; manter `json!` nas legadas até migração por tool com teste de paridade de schema publicado. |
| `outputSchema`/`structuredContent` | Completar nas 3 faltantes (`ax_snapshot`, `human_control`, `vault_fill`) e validar com `schema_mismatch` já existente; erro de forma = `isError:true` com texto genérico, nunca panic. |
| Progresso/eventos | MCP progress notifications têm path próprio no protocolo 2026; **não** reutilizar o canal de frames do `rowser-stream` (WS binário+HITL) como se fosse MCP progress — são contratos diferentes (§3.3). |
| Erros | Tool-level (usuário vê, `isError`) vs protocol-level (JSON-RPC, opaco): adotar a distinção do `rmcp` **[E]** no server próprio — hoje tudo vira `ToolOutput::error` ou `anyhow` **[C]**. |
| Rate-limit/lease | Por **sessão/agente** (`_meta` session id já validado) + lease por aba/Raptor com fencing; HTTP remoto exige também throttle por principal OAuth — capability atual não cobre isso. |
| Multi-agente | Isolamento por Raptor/aba (`spawn_raptor`, `hunt`, lease, `GatedTab` do HumanControl): o **estado** é do relay, o cliente MCP é stateless — alinhado ao MCP 2026 stateless **[E]**. |

O que **não** fazer: trocar o server atual por `rmcp`/`rust-mcp-sdk` só por estética. O server atual
já fala as duas eras, skills, surfaces por cliente e headers de sessão — troca só com paridade
medida em suíte de conformance (§5-S1) e sem tocar as 35 tools default/flag OFF.

### 3.3 Orquestração multi-agente: Hunt/Raptors/leases/flare/human_control/rowse-stream [C]

- **`hunt`** (P1-09, atrás da flag): tasks 1..8 validadas **antes** de spawnar qualquer Raptor,
  sem `eval`/`script`/`steps`/segredo; `collectAll` devolve parciais `ok:false`, `failFast` cancela
  irmãos, `supervise` repõe 1× task com `driver_lost` em collectAll **[C]**(`rowse.rs:3100-3119,3811-3871`).
  É o “agente como cliente” correto: o orquestrador (opencode/FEFO) chama `hunt`, o Pack agenda.
- **Leases**: por aba, fencing number, enforcement opt-in; `act`/`vault_fill`/`vault_totp` entram no
  gate de lease **[C]**(vault state/P3-07). Lacuna honesta: enforcement default consultivo — multi-agente
  sério exige ligar `write|all` por decisão do operador, não por lib nova.
- **Flare/HumanControl**: `request_flare` pausa só a aba via `handoff`; `human_control` (take_over/
  release, lease por Raptor+aba+origem+challenge, token **nunca** devolvido pela tool) é o ator nativo
  do `rowser-stream` (WS binário + ack, ADR-2) **[C]**(`SECURITY.md:213-238`; `stream-research.md` §2/§7).
  Não confundir os três canais: MCP tools (agente), WS do stream (humano), eventos `handoff.state`
  (observabilidade). Misturar frame JPEG em `structuredContent` seria regressão de contrato.
- **Agentes como clientes**: hoje são clientes MCP (opencode plain / outros execute). Um SDK Rust
  (`rmcp` client) ou TS só faz sentido para harness de teste e para embedders fora dos três CLIs —
  **não** como caminho primário, porque cada SDK novo é superfície para manter (§4-P1).
- **opencode como base (2.5.1, premissa do brief)**: plugins/commands/agents/subagents e a surface
  `plain` já compõem o loop; o `execute` (QuickJS em `browse-script`, host com `MAX_INFLIGHT_TOOLS=16`
  **[C]**`host.rs:19-25,115-124`) é o code-mode para clientes sem tools nomeadas — manter, com a guarda
  de segredo do P0-R3 (recusa `page.evaluate` com registry cheio) **[C]**. Melhorias cabíveis até a
  fase 6 **sem trocar a base**: schemas tipados, `outputSchema` completo, token counting real,
  progress notifications, auditoria metadata-only por sessão — todas atrás da flag, default intacto.

### 3.4 Contagem local de tokens [C+E+P]

**Hoje [C]:** `ax_snapshot` estima `char_budget = max_tokens * 4` (`rowse.rs:722`), estima por nó
`ref+role+name+state+24` (`:732`), clamp `maxTokens` 100..20000 default 2000 (`:502,833`, texto diz
“heuristic”). Erro típico de `chars/4`: subestima em CJK/código/emoji e superestima em prosa PT/EN —
aqui **[P]** estimativa qualitativa, sem bench local; o aceite P3-09 já exigia “tokenizer real” e
corpus ≥10 páginas (PHASE-HANDOFF fase 3) — **não fechado**.

**Desenho [P]:** lane de benchmarking (§5-S3) comparando, no mesmo corpus AX real: (a) `chars/4` atual,
(b) `tiktoken-rs` `o200k_base`/`cl100k_base`, (c) HF `tokenizers` com o `tokenizer.json` do modelo-alvo
declarado. Métricas: erro % vs contagem do provedor (usage reportado), latência p95 por snapshot,
RSS do vocab carregado. Regras: contagem é **offline/cacheável por modelo** (carregar 1 tokenizer por
vez, fora do caminho quente de frame); nunca bloquear `collect_ax` esperando rede; se o modelo-alvo
for multi-modelo (opencode roda vários), o budget do Rowser usa **um** tokenizer de referência
documentado + margem, e o cliente continua dono da contagem final do prompt. Dependência pesada
justificada só se o erro cair de forma medida e a latência ficar < ~1% do snapshot.

### 3.5 Segurança/isolamento: credenciais e PII na camada de transporte [C+E+P]

Modelo atual **[C]** (preservar em qualquer integração): segredo só via `fill_secret`
(`vault://…`), resolvido **dentro do relay** (pair-check origem/frame, capability HMAC v1 single-use
bind `(ref,origin,tab,fh)`, recheck TOCTOU); agente vê só `[hidden: N characters]`. Registry
anti-egresso por aba em memória recusa/redige `eval`, `extract world:"main"`, `pdf`, leitura de
console, `webmcp` e HAR com segredo preenchido; todo resultado/log passa por scrub (raw/JSON/
URL-encoded) **[C]**(`SECURITY.md:13-65`; `technical-nuances.md` §6). `ax_snapshot` nunca lê valor de
campo (descarta `StaticText` sob editável, `rowse.rs:697-701`) e `act` nunca ecoa texto **[C]**(`:1969`).

Ameaças e mitigações ao cruzar com LLMs/MCP [P]:

| Ameaça | Mitigação (camada) |
|---|---|
| Credencial de provedor LLM vaza para página/contexto | Chave de provedor vive no cliente/gateway do operador, **nunca** em tool arg, AX, snapshot ou log do Rowser; Rowser não conhece chave de LLM. |
| Prompt injection via conteúdo da página (AX/texto = não confiável) | Delimitar dado vs instrução no cliente; `act` por `backendNodeId` com recheck, sem CSS/nome da página, sem JS vindo do modelo além do `execute` guardado; `hunt` sem `steps`/`eval`. |
| Schema errado vira comando errado | `outputSchema` completo + validação subset já existente; futuro: struct→schema em compilação (`schemars`/`rmcp`) para tools novas. |
| PII/segredo em log/audit de gateway | Gateway (se um dia houver) com redação **antes** de persistir e auditoria só metadata (ids, contagens, outcome) — mesmo padrão do relay; cache semântico **proibido** para prompt com dado de página. |
| OAuth remoto fraco (audiência/iss) | Resource-server com `aud` do próprio Rowser, `iss` estrito, scopes por surface (`plain`≠`execute`); stdio local continua sem OAuth (confiança do processo filho). |
| Multi-tenant cross-session | Lease por aba/Raptor + session id validado (§3.1); principal OAuth ≠ session id — não confundir os dois no HTTP futuro. |

### 3.6 FEFO, fases 0–6 e marca [C+P]

FEFO já é o framework de orquestração/lanes/handoff (grafo, vault, `fefo handoff`, subagents em
ondas) **[C]**(AGENTS do workspace; `PHASE-HANDOFF.md` §2) — por isso frameworks de agentes Rust
(Rig/Swarms) **duplicariam** o que o FEFO/opencode já fazem com evidência `path:line` e handoff
determinístico. Por fase **[P]**:

- **F0–F1 (agora)**: manter server próprio + 35 tools default/flag OFF; completar `outputSchema`
  faltantes; bench de tokenizer (S3). Nenhuma lib nova de agente/MCP no workspace.
- **F2–F3**: Imprint/Perception consomem budget real se S3 aprovar; `ax_snapshot` com `outputSchema`.
- **F4**: HumanControl/Flare fora do MCP estruturado (canal próprio, já decidido); eventos
  `handoff.state` metadata-only podem virar resource/notificação MCP **depois**, com contrato separado.
- **F5**: vault continua no relay; gateway de LLM **não** substitui `rowser-vault`.
- **F6**: intocado — gate P6-03 do operador; nada desta nota abre engine própria (§4). Marca:
  superfície pública é `rowser`/`ephemeral-browse` (org `ephemeral.co`, SPEC-GEMINI), libs de
  terceiros ficam em `Cargo.toml`, nunca no nome da tool **[C]**(business-nuances §1-4).

## 4. Recomendações acionáveis (P0/P1/P2)

### P0 — adotar agora (sem trocar plataforma)

1. **Manter o MCP server próprio** (stdio, duas eras, skills, surfaces) como contrato público para
   opencode/Claude/Codex; **não** adotar Rig/Swarms/`llm` como base de orquestração.
2. Completar **`outputSchema`** de `ax_snapshot`, `human_control`, `vault_fill` (hoje `None` **[C]**)
   reusando `browse_core::output_schema` + teste `schema_mismatch`; manter default 35/flag OFF.
3. Adotar a **distinção de erros** tool-level vs protocol-level (referência `rmcp` **[E]**) no server
   próprio: forma inválida de request ≠ tool que rodou e falhou.
4. Registrar o **modelo-alvo de tokens** (decisão de operador/cliente) e abrir o bench S3 (§5);
   até lá, manter `chars/4` declarado como heurística no schema (já está **[C]**`rowse.rs:833`).

### P1 — com gatilho medido (spike antes de dependência)

1. **Spike `rmcp` 3.14.0** (§5-S1): gerar schemas de 2–3 tools Rowser via structs+`schemars` e um
   Streamable HTTP mínimo atrás de flag; promover só com paridade de protocolo + schema publicado.
2. **Spike `rust-mcp-sdk` 2.1.1** (§5-S2) no mesmo harness, se S1 mostrar custo alto de integração
   HTTP/OAuth; escolher **um** SDK de HTTP, nunca os dois.
3. **Tokenizer real** (§5-S3) se erro de `chars/4` > limiar definido no bench (sugestão [P]: erro
   mediano >15% no corpus AX) — começar por `tokenizers` do modelo-alvo, não por `tiktoken-rs` genérico.
4. **`rstructor` só em harness** de respostas estruturadas de agente (extração/classificação fora do
   caminho de comando), build `derive`-only primeiro; nunca como parser de conteúdo de página.
5. **Gateway só se** houver ≥2 provedores fora do opencode **e** teste de redação §5-S6 passar;
   mesmo assim, avaliar componente Apache (`llm` interno) vs ELv2 principal com revisão de licença.

### P2 — nunca / fora de escopo agora

1. **Nunca** embarcar Candle/mistral.rs no browser/relay como dependência de produção sem caso
   offline medido; inferência local, se um dia, é processo separado com pesos fora do binário.
2. **Nunca** furar P6-03/fase 6 por esta nota; **nunca** trocar as 35 tools default ou o flag OFF;
   **nunca** cache semântico de prompt com dado de página; **nunca** chave de provedor LLM em contexto
   de tool/página/log.
3. Não construir sobre MCP sampling/roots/logging (deprecated SEP-2577 **[E]**); não escrever parser
   SSE próprio se um cliente HTTP nascer (§2.3).

## 5. Backlog de experimentos/spikes e critérios de aceite mensuráveis

Todos isolados (worktree/`/tmp`, sem segredo, sem browser vivo), com tabela + decisão go/no-go **[P]**:

| ID | Spike | Aceite mensurável |
|---|---|---|
| S1 | `rmcp` 3.14.0: structs→schema p/ `act`+`hunt`; server stdio mínimo + Streamable HTTP local | schema publicado byte-comparável ao atual; `initialize`+`server/discover`; paridade de erro tool/protocol; latência p95 `tools/list` sem regressão vs server próprio |
| S2 | `rust-mcp-sdk` 2.1.1 (mesmo harness de S1, Axum) | mesmos itens de S1 + handshake OAuth local (aud/iss) rejeitando token de outra audiência; decisão: escolher 0 ou 1 SDK |
| S3 | Tokenizer: `chars/4` vs `tiktoken-rs` vs HF `tokenizers` (modelo-alvo declarado) em corpus AX versionado | erro % vs usage do provedor (mediana/p95), latência p95/snapshot, RSS; go só se erro mediano >15% **e** p95 <1% do snapshot |
| S4 | `rstructor` derive-only: extrair plano estruturado de texto de agente (fixture, sem página real) | % válido 1ª tentativa e após retry (limite explícito), custo em tokens do re-ask; no-go se retry virar loop sem teto |
| S5 | Fuzz prompt-injection: páginas-fixture com instruções em AX/texto contra `act`/`hunt`/`execute` guardado | 0 comandos derivados de texto de página (sem `backendNodeId` válido/recheck); qualquer execução = no-go e correção antes de promover schema novo |
| S6 | Redação (só se gateway for cogitado): fixture PII/segredo em prompt+resposta através do candidato | 0 ocorrências em trace/log persistido; cache desliga com dado de página; licença do componente usado aprovada |
| S7 | Conformance MCP do server próprio (eras + skills + surfaces) em suíte fixa | lista de casos verde antes/depois de qualquer troca de SDK; contagens 35/36 e 47/46 conferidas via `tools/list` real (hoje derivado **[C]**) |

## 6. Riscos, limites e ameaças à validade

- **Ecossistema em movimento**: MCP 2026-07-28 stateless muda transporte/sessão; `rmcp` já está na
  3.14 e `rust-mcp-sdk` foi de 0.8 a 2.1 em 2026 **[E]** — pinar versão e rodar S7 a cada upgrade.
- **Claims de fornecedor não reproduzidos**: conformance “100%/Tier 1” (rust-mcp-sdk), benchmarks de
  Swarms RS, números do LangDB hospedado e do inner `llm` do vLLora são **[E-declarado]**; nenhum foi
  executado nesta lane.
- **Versões secundárias**: Rig 0.44 (doc) vs 0.47 (crates.io); mistralrs 0.7.0 (anúncio) vs 0.8.1
  (listagem secundária); `llm`/`llm-chain` sem fonte primária lida — tratar como não-verificado (§7).
- **Supply-chain**: cada SDK novo (rmcp/rust-mcp-sdk/tokenizers) puxa árvores grandes (axum/hyper/
  reqwest/oauth); `cargo deny`/auditoria de licenças é parte do aceite de qualquer spike promovido.
- **Licenças**: ELv2 (vLLora principal) não é OSI; badges do Candle divergem no README — conferir
  LICENSE na versão pinada; `schemars` pode mudar schema gerado entre versões sem breaking change.
- **Modelos/tokens**: tokenizer exato é por modelo/versão; modelo-alvo do opencode pode trocar e
  invalidar o bench — registrar modelo, tokenizer e data junto da medição.
- **Privacidade/segurança**: qualquer HTTP remoto sem OAuth aud/iss estrito vira superfície nova;
  redação em gateway não substitui registry/scrub do relay nem o fill cego.
- **Limite desta lane**: pesquisa documental, sem compilar spikes, sem medir latência de SDKs e sem
  tocar o server vivo — números de latência/erro são critérios de aceite futuros, não resultados.

## 7. Fontes (URL · data de acesso 2026-12-15 · tipo/limitação)

| Fonte | URL | Tipo/limite |
|---|---|---|
| Rig (README: provedores, tools, pré-1.0, MIT) | https://github.com/0xPlaygrounds/rig | [E] primária · versão doc 0.44 vs crates 0.47 |
| Rig instalação | https://rig.rs/docs/installation/ | [E] primária |
| Swarms RS repo + crates.io 0.1.5 + site 0.3.0 | https://github.com/The-Swarm-Corporation/swarms-rs · https://crates.io/crates/swarms-rs · https://www.swarms.ai/swarms-rs | [E-declarado] benchmarks do fornecedor |
| crate `llm` (crates.io) | https://crates.io/crates/llm | [E-parcial] só snippet; versão/licença não confirmadas |
| `rmcp` workspace/Cargo + README (3.14.0, Apache-2.0, MSRV 1.88, features) | https://raw.githubusercontent.com/modelcontextprotocol/rust-sdk/main/Cargo.toml · https://github.com/modelcontextprotocol/rust-sdk | [E] primária |
| `rust-mcp-sdk` 2.1.1 / `rust-mcp-axum` 2.0.3 (crates.io/docs.rs) | https://crates.io/crates/rust-mcp-sdk · https://github.com/rust-mcp-stack/rust-mcp-sdk | [E] via listagem; claims Tier1/conformance do projeto |
| MCP 2026-07-28 RC (stateless, headers, schema) | https://blog.modelcontextprotocol.io/posts/2026-07-28-release-candidate/ · https://blog.modelcontextprotocol.io/posts/2026-07-28/ | [E] oficial |
| AWS AgentCore MCP 2026-07-28 (secundária técnica) | https://aws.amazon.com/blogs/machine-learning/how-agentcore-gateway-supports-the-mcp-2026-07-28-spec/ | [E-sec.] |
| `rstructor` 0.6.0 (crates.io/docs.rs/README) | https://crates.io/crates/rstructor · https://github.com/clifton/rstructor | [E] primária via listagem |
| `schemars` 1.2.3 (crates.io) | https://crates.io/crates/schemars | [E] primária via listagem |
| `eventsource-stream` / `reqwest-eventsource` 0.4.0 | https://docs.rs/eventsource-stream/ · https://crates.io/crates/reqwest-eventsource/0.4.0 | [E] docs.rs |
| Candle (README: CUDA/Metal/WASM/quant.) | https://github.com/huggingface/candle · https://huggingface.github.io/candle/guide/installation.html | [E] primária · conferir LICENSE pinada |
| mistral.rs / `mistralrs` | https://github.com/EricLBuehler/mistral.rs · https://crates.io/crates/mistralrs | [E-sec.] versão 0.7.0/0.8.1 divergente |
| HF `tokenizers` (1.0.0-rc.5, tk-encode) | https://github.com/huggingface/tokenizers | [E] primária (README raw) |
| `tiktoken-rs` 0.5.9 (README: OpenAI-only) | https://github.com/zurawiki/tiktoken-rs · https://crates.io/crates/tiktoken-rs/0.5.9 | [E] primária via busca |
| LangDB→vLLora (redirect, ELv2, MCP tracing) | https://github.com/langdb/ai-gateway → https://github.com/vllora/vllora | [E] primária · hospedado ≠ OSS |
| LangDB docs hospedadas (routing/guardrails) + perfil secundário | https://docs.langdb.ai · https://apio.sh/apis/langdb · https://unicornfactories.com/tools/langdb | [E-sec.] planos pagos; não é o repo OSS |
| Rowser local: MCP/surface/tools/security | `/tmp/opencode/rowser-integration/docs/rowser/{MCP,TOOLS,SECURITY,INTEGRATION,RESEARCH-ACTIONS}.md` · `rust/crates/browse/src/{mcp,agents}.rs` · `browse-relay/src/{surface,rowse,human_control}.rs` · `browse-core/src/lib.rs` · `browse-script/src/host.rs` | [C] leitura nesta lane |
| Vault Rowser + handoffs | `docs/vault/fronts/rowser/{00-INDEX,technical-nuances,business-nuances,state-2026-12-15,research-synthesis}.md` · `PHASE-HANDOFF.md` · `ADDENDUM §7/7.1/7.2` · `SPEC-GEMINI.md` · `stream-research.md` · `rust-*-research.md` (irmãs) | [C] |

