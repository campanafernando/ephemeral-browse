# Operator prompts — phases 0–12

> **Provenance record (2026-12-17).** Dated, not canonical. Collects the operator's initial
> session prompts across Rowser phases 0–12 (plus the in-session operator directives for
> phases 11–12 that shaped later work) so the operator's full intent can be revalidated later.
> Prompt wording is preserved verbatim in its original language (Portuguese); only the
> headings, provenance notes and normalization rule below are written in English. Canonical
> docs start at [`../README.md`](../README.md); research index: [`README.md`](README.md).

## Scope, provenance and normalization

- **Verbatim rule:** every quoted prompt block reproduces the operator's original text
  character-for-character, including typos, punctuation, line breaks and language. No wording
  was edited, summarized, translated or reflowed.
- **Normalization rule (machine-local absolute path prefixes only):** the prefixes in the
  table below were substituted with placeholders; nothing else in the prompt text changed.
  The DB verification comparisons were made against the unnormalized source texts.

| Placeholder | Original machine-local prefix (described without the literal forbidden path string) |
|---|---|
| `<browser-session-dir>` | FEFO runtime temp root (the `fefo` directory under the system temp root) + `/ephemeral/rowser-20261215` (the Rowser session directory) |
| `<fefo-runtime>` | bare FEFO runtime temp root (not followed by `/ephemeral/rowser-20261215`; one occurrence in the Phase 8 prompt) |
| `<tmp-opencode>` | the OpenCode temp root (the `opencode` directory under the system temp root) |
| `<workspace>` | `/root/home/fefo/personal/EPHEMERAL` |
| `<browser-mirror>` | `/root/home/fefo/personal/rowser` |
| `<ephemeral-opencode>` | `/root/home/fefo/personal/ephemeral-opencode` |

- **Provenance:** each phase states its session identifier where recorded and its source file
  or handoff section. Phase 0/1, Phase 7, Phase 8, Phase 10 and Phase 12 initial prompts were
  checked read-only against the OpenCode DB (`session_message`, `type='user'`, first user
  message, `seq=5`) and match the source text before normalization. Phase 10 follow-up
  directives (seq 139/2034/2278) and Phase 12 follow-up directives
  (seq 404/474/868/1896) were extracted verbatim from that same DB, read-only (`mode=ro`).
- **Secrets/PII scan:** the assembled prompt and directive texts were scanned with
  email/CPF/token/private-key regexes. No real secret, credential or PII value was found; no
  redaction was needed. The only email matches are the operator-directed commit identity
  `103765355+campanafernando@users.noreply.github.com` (GitHub noreply address, kept by
  explicit exemption). `vault://` occurrences are syntax placeholders in operating rules
  (for example `fill_secret vault://`), not secret references or values.
- **Phase 9 note:** Phase 9 has no separate initial prompt; it was a continuation inside the
  Phase 8 session, as recorded in `<browser-session-dir>/PHASE-9-HANDOFF.md` (continuation of
  Phase 8 executed in that session).

## Phase index

| Phase | Session (where recorded) | Source of prompt text |
|---|---|---|
| 0/1 | `ses_d89563394ffeimyJYrjSy8Fv7S` | `<browser-session-dir>/PROMPT.md` (checked against DB first user message) |
| 1→2 | separate top-level session (not named in prompt file) | `<tmp-opencode>/rowser-next-session-prompt.txt`; additional block in `<browser-session-dir>/PHASE-2-HANDOFF.md` §7 (Appendix A) |
| 3 | `ses_d862ddaf4ffeevMK3F6BBaIPLL` (per `PHASE-3-HANDOFF.md` header) | `<tmp-opencode>/rowser-phase3-prompt.txt` |
| 4 | handoff-driven session (no session id in prompt source) | `<browser-session-dir>/PHASE-4-HANDOFF.md` §7 "Prompt pronto" fenced block |
| 5 | `ses_d855673a0ffehPudzmDkmLakIY` (per `PHASE-5-HANDOFF.md` §0) | `<tmp-opencode>/rowser-phase5-prompt.txt` |
| 6 | `ses_d84634acfffe5G14E2LkVJQ6r9` (per `README.md` historical Phase 6 header) | `<tmp-opencode>/rowser-phase6-prompt.txt` |
| 7 | `ses_d83213db5ffev18tfiDRlsJIWY` (per `README.md` / handoff; checked against DB first user message) | `<tmp-opencode>/rowser-phase7-prompt.txt` |
| 8 (incl. 9 continuation) | `ses_d7fd838e1ffeBW2EcbMQOcx76J` (checked against DB first user message; phase 9 continuation per `PHASE-9-HANDOFF.md`) | `<tmp-opencode>/rowser-phase8-prompt.txt` |
| 10 | `ses_d7f0919f0ffeTv86eGR8mcaIUp` | `<tmp-opencode>/rowser-phase10-prompt.txt` (equals DB `seq=5`) |
| 11 | inside `ses_d7f0919f0ffeTv86eGR8mcaIUp` | DB user messages `seq=139`, `seq=2034`, `seq=2278` |
| 12 | `ses_d7c96a9c2ffeUA7Jzybk055G53` | `<tmp-opencode>/rowser-phase12-prompt.txt` (equals DB `seq=5`) + DB follow-ups `seq=404`, `seq=474`, `seq=868`, `seq=1896` |

## Phase 0/1 — initial session prompt

**Provenance:** session `ses_d89563394ffeimyJYrjSy8Fv7S` ("Rowser — Fase 0 + desenho (fases
1–6)"), source `<browser-session-dir>/PROMPT.md`; verified equal to the first user message
(`seq=5`) in the OpenCode DB.

```text
Você é o Arquiteto Principal de Sistemas da ephemeral.co para o produto **Rowser** (browser
dedicado para agents). Esta sessão é dedicada ao Rowser (Fase 0 + desenho das fases 1–6). Execute
de forma sequencial e fluida; o operador quer interferir o mínimo possível.

## Leia primeiro (é o contrato desta sessão)
1. `<browser-session-dir>/README.md` — handoff com a realidade do código e as fases.
2. `<browser-session-dir>/SPEC-GEMINI.md` — spec de origem (taxonomia Swarm, 6 pilares).
3. `<browser-session-dir>/*/report.md` — 6 pesquisas: `reality-map`,
   `chromium-feasibility`, `rowser-mcp-plan`, `agentic-integration`, `brand-org`, `infra-research`
   (resumo da infra também em `<ephemeral-opencode>/docs/infra-hosting-research-2026-12-15.md`).
4. `<ephemeral-opencode>/docs/session-close-2026-12-14.md`, `secrets-llm.md`,
   `secrets-security.md`, `automation-centralization.md`.
5. `<browser-session-dir>/brand/BRAND.md` (+ os 3 JPGs do material visual original;
   não redesenhe nem altere — use como está). O material está espelhado em `<browser-mirror>/`
   (repo recém-criado, `commit 60e45ea`) e no Drive `rowser/` (brand/, docs/, research/).

## Realidade (não invente o que não existe; não reabra decisões)
- Fork `ephemeral-browse` (`/root/home/fefo/personal/ephemeral-browse`, branch
  `federation-close-integration` @ `5d70108`, 9 crates: `browse-core`, `browse-cdp`, `browse-bidi`,
  `browse-page`, `browse-capture`, `browse-relay`, `browse-script`, `browse-conformance`, `browse`;
  ~66k LOC, 733 testes; upstream `anomalyco/browse` v0.4.0 mergeado). É control plane Rust que fala
  com a extensão Chrome (protocolo v3; extensão 0.3.1 no Chromium remoto) + Firefox via BiDi.
  **NÃO é** embedder `//content` do Chromium. Segurança cega já existe e deve ser preservada:
  `fill_secret` com capability HMAC v1, bind ref/origin/tab/fh, replay cache, lease opt-in
  (`OPENCODE_BROWSER_LEASE_ENFORCE`), guardas de egresso (eval 2 worlds, extract main, pdf, console,
  webmcp, query/execute, HAR scrub), guarda de senha revelada, registry por aba, sha256/origin no core.
- `ephemeral-opencode`: painel thin-api (CRUD segredos por mídia, PERSONA), OpenBao (KV v2
  `browser/*`+`pii/*`, AppRole panel/resolver/break-glass 24h), `openbao-adapter` (capability on,
  origin-less 403), `browser-stream`, relay guard (`scripts/browse-relay-guard.sh`) que restaura
  resolver+capability do cofre. OpenCode 2.5.1; MCP `browse`/`fefo`/`railway`.
- Decisões JÁ tomadas: fases 0–5 na base CDP/extensão; `//content` só na fase 6 com gatilho objetivo
  e 1,5–2 FTE C++; Fase 0 = rename mínimo do CLI/pacote para `rowser` mantendo crates `browse-*`,
  env `OPENCODE_BROWSER_*`, protocolo v3, versão 0.4.0, alias `ephemeral-browse`; zero mudança na
  superfície MCP na Fase 0; serde o updater isolado do upstream; Relay vivo NÃO é para tocar.
- Regras do operador: sem segredo/PII em prompt/log/doc; não reinstalar/reiniciar o relay vivo
  (`/root/.local/bin/ephemeral-browse`, porta 19988) nem tocar o browser/extensão; commits LOCAIS;
  sem push/deploy; documento em PT-BR, identificadores/código em inglês.

## Entregáveis desta sessão (fase 0 + desenho)
1. **Fork → `rowser` (branch nova `rowser-phase0` a partir de `5d70108`, em worktree próprio
   `<tmp-opencode>/rowser-phase0` ou similar — nunca no worktree do relay vivo):**
   - Pacote/binário/CLI `browse` → `rowser` (alias `ephemeral-browse`), sem renomear crates `browse-*`.
   - `--help`/comandos com marca Rowser; títulos/descrições de docs; `apps`/`mcp`/`serve` seguem iguais.
   - Isolar updater do upstream (não puxar `@opencode/browse` release); manter `--version 0.4.0`.
   - Docs: `README.md` com identidade Rowser (paleta #0F172A/#D9531E/#475569/#94A3B8, link
     `rowser.ephemeral.co`, glossary Swarm), `docs/rowser/{ARCHITECTURE,MCP,SECURITY,BRAND}.md`
     (arquitetura fases 0–6 com critérios de aceite; 35 tools atuais ↔ autoria Swarm; garantias;
     marca). Referenciar os assets em `brand/` sem redesenhar.
   - Gates: `cargo test --workspace --locked -- --test-threads=1` com Chrome real
     (`BROWSE_TEST_CHROME=<tmp-opencode>/chrome/chrome-linux64/chrome`,
     `CARGO_TARGET_DIR=<tmp-opencode>/target-next`), `cargo clippy --workspace --all-targets --locked -- -D warnings`.
     Ajustar testes que citam o binário `browse` → `rowser` (sem enfraquecer).
   - Commit local na branch; reportar diffstat + contagens.
2. **Contrato das 9 tools-alvo** (`docs/rowser/TOOLS.md` no mesmo repo ou em `<browser-mirror>/docs/`):
   `spawn_raptor`, `hunt`, `navigate`, `ax_snapshot`, `act`, `vault_fill`, `request_flare`,
   `imprint_save`, `imprint_clone` — args, retornos, erros, mapeamento 1:1 para tool atual
   (ou "novo — fase N"), garantias de segredo/anti-egresso e exemplo de chamada por agente.
3. **Se houver tempo (fase 1 protótipo, opcional, branch separada):** crate/teste provando
   `Target.createBrowserContext` no CDP (`browse-cdp`) com 2 contextos isolados (cookies separados)
   e, se viável, `proxyServer` por contexto; acceptance test de egress/auth 407 documentado.
   Sem tocar o relay vivo nem o `opencode.json` global.
4. **Atualizar handoff** `<browser-session-dir>/README.md` (seção "Log desta
   sessão": o que foi feito, commits, testes, decisões novas, pendências objetivas) e escrever
   `<browser-session-dir>/report.md`. Atualizar `<browser-mirror>`
   com os docs novos (commit local).

## Critério de pronto
- Branch `rowser-phase0` com binário `rowser` funcionando, workspace verde e clippy limpo;
  docs Rowser (ARCHITECTURE/MCP/SECURITY/BRAND/TOOLS) escritos; handoff e report atualizados;
  relay vivo intacto (status 35 tools, extensão conectada, 0 abas); nenhum segredo/PII em lugar nenhum.
- Em dúvida de decisão do operador (infra, //content, apagar prod), registre a pergunta no report e
  siga com o default seguro. Não pare para perguntar o que está decidido acima.
```

## Phase 1→2 — next session prompt

**Provenance:** source `<tmp-opencode>/rowser-next-session-prompt.txt` for the Phase 1→2
top-level session (Phase 1 focus and Phase 2 responsibility). The prompt-ready block also
present in `<browser-session-dir>/PHASE-2-HANDOFF.md` §7 "Prompt pronto (sessão top-level
Fase 2)" is reproduced verbatim in [Appendix A](#appendix-a--phase-2-handoffmd-7-prompt-ready-block).

```text
Você é a sessão-orquestradora top-level (alto nível) do Rowser, modelo
opencode-go/deepseek-v4.1-flash (DeepSeek V4.1 Flash 1214, variante max;
confirme via /api/model — o catálogo local pode rotular 1017). Leia primeiro:
<browser-session-dir>/PHASE-1-HANDOFF.md (contrato desta
sessão: Etapa 0 Fase 0 → Etapa 1 foco Fase 1 → Etapa 2 responsabilidade Fase 2),
depois PHASE-HANDOFF.md §2, docs/rowser/ROADMAP.md §12/§5/§10 e
docs/rowser/RESEARCH-REUSE.md (repo ephemeral-browse, integração @ 9bef366 /
docs @ f70491e), PHASE-1-CONTINUE.md, PHASE-2-HANDOFF.md e o vault
docs/vault/fronts/rowser/00-INDEX.md (rode: fefo vault --changed; depois
fefo graph --query phase1). Não reabra decisões do PHASE-1-HANDOFF §2.
Missão: Etapa 0 — preparar P0-R1 local (PR/merge rowser-phase0, sem push sem
autorização) e registrar P0-R2 (org/visibilidade/licença, gate do operador),
confirmando P0-R3/P0-R4 e evidências; Etapa 1 (foco) — validar §12 @ 9bef366
(soak 1h, test8 1094/0/2, 407 HTTP+CONNECT, 100 contexts, kill+supervisor,
egress/WebRTC, LA-P0, tools/list 35/36/46/47, fmt/clippy) e fechar/registrar
aceite formal das ressalvas (egress público/STUN/DNS formal com fixture segura
sem credenciais, TLS cert confiável sem flag insegura, decisão capability-mint
proxyRef, SOCKS5/Digest/NTLM se requerido, aceite 100-contexts browser-level);
Etapa 2 — responsabilidade Fase 2 em paralelo onde não conflitar (lanes P2-01..10
de PHASE-2-HANDOFF §5, gates F/G1/G2, research PF/LA só com gatilho; nunca
iniciar a Fase 6/P6-03). Orquestre com subagents em ondas (lanes disjuntas +
CONTRACT.md, ≤4 pesadas/wave, ladder free/fallback, caveman entre agentes);
integre só após report+diff+checks. Sem browser vivo/relay (Chrome só headless
próprio); segredo só via fill_secret vault://, gates humanos via handoff, sem
valor em chat/log; commits locais, sem push/deploy. Ao fechar, atualize
README/report/PHASE-1-CONTINUE/PHASE-2-HANDOFF/vault (fefo vault --changed) e
escreva PHASE-2-HANDOFF.md (ou PHASE-2-CONTINUE.md se não fechar), encerrando
apontando o caminho.
```

## Phase 3 — initial session prompt

**Provenance:** session `ses_d862ddaf4ffeevMK3F6BBaIPLL` (recorded in
`<browser-session-dir>/PHASE-3-HANDOFF.md` header, "Rowser — Fase 3 (Perception) —
orquestrador 1214"), source `<tmp-opencode>/rowser-phase3-prompt.txt`.

```text
Você é a sessão-orquestradora (top-level) da Fase 3 do Rowser (Perception), preservando o
trabalho das fases >2. Leia primeiro, nesta ordem:
1) <browser-session-dir>/PHASE-3-HANDOFF.md INTEIRO (contrato Fase 3:
   §1 estado medido @9d9e5f6/3e09994, §2 decisões, §3 §12-3 + §3.1 tudo que falta, §3.2 ondas,
   §4 research considerations, §5 ferramentais/OpenCode/modelos free 1214, §6 riscos, §7 este prompt)
2) <browser-session-dir>/PHASE-2-HANDOFF.md §8 (estado Fase 2 + ressalvas)
3) <browser-session-dir>/PHASE-HANDOFF.md §2
4) docs/rowser/ROADMAP.md §5/§10/§12 + RESEARCH-REUSE.md (repo ephemeral-browse,
   rowser-integration @ 9d9e5f6; código do gate @ 3e09994)
5) Vault EPHEMERAL docs/vault/fronts/rowser/00-INDEX.md + state-2026-12-15.md +
   phase2-imprint.md + tooling-opencode-1214.md
   (rode: fefo vault --changed; depois fefo graph --query phase2/phase1/imprint)
Não reabra decisões do PHASE-2-HANDOFF §2. Não inicie a Fase 6 (gate P6-03 do operador);
Fase 0 PR/org (P0-R1/R2) seguem parked (P0-R1 fmt FAIL/PR local parked). Meça o estado real
(SHA/status/testes) antes de agir. Fase corrente = 3 (Perception): corpus ≥10 páginas +
tokenizer/modelo-alvo (LA-P0-03), round-trip ≥95%, bench p95 <500 ms/5k nós + caps AX,
SoM só com B10, OOPIF coberto ou documentado, `mode:"aria"` byte-idêntico. Paralelas
permitidas (≤4 pesadas/wave): P4-relay (B10 no stream → unificar request_flare/HumanControl →
gate protocol_send → reaper durável, fix expect audit.rs:177), P5-vault, research só com
gatilho (PF-P0/P1 baseline antes de cortes, LA-P0-03/LA-P1, P6-01 corpus ≥200; NÃO P6-02 sem
gatilho). Orquestre em ondas: subagents disjuntos com CONTRACT.md+report+DONE, lane free
preferida `opencode/deepseek-v4.1-flash-free#max` enquanto a janela free existir (probe antes;
se usage limit, ladder/pausar; não converter automático para pago; avisar antes de
opencode-go/deepseek-v4.1-flash#max), ≤3 lanes/modelo/wave ≥2 modelos free, ≤4 pesadas.
Gates por lane: F + G1 + testes nomeados (Chrome real quando o aceite exigir,
--test-threads=1); G2 final isolado sem outra lane Chrome em paralelo. Integre só após ler
report+diff+checks; commits locais sem push/deploy/merge; sem browser vivo/relay :19988;
Chrome só headless próprio; segredo só fill_secret vault://; gates humanos via handoff (nunca
valor em chat/log). Documente cada passo (evidência medida comando/log/totais/SHA, decisões,
TODOS gaps/limitações/riscos e próximo passo) nos reports, docs/rowser/, handoff README/report
e vault (`fefo vault --changed`); espelhe docs no repo local rowser com commit local (sem push/
Drive). Ao fechar o §12 da Fase 3, atualize README/report/vault e escreva PHASE-4-HANDOFF.md
(ou PHASE-3-CONTINUE.md se não fechar), encerrando apontando o caminho.
```

## Phase 4 — initial session prompt

**Provenance:** `<browser-session-dir>/PHASE-4-HANDOFF.md` §7 "Prompt pronto (sessão
top-level Fase 4)", fenced `text` block, reproduced verbatim.

```text
Você é a sessão-orquestradora (top-level) da Fase 4 do Rowser (Flare/HITL), preservando o
trabalho das fases >4 e o fechamento técnico da Fase 3. Leia primeiro, nesta ordem:
1) <browser-session-dir>/PHASE-4-HANDOFF.md INTEIRO (contrato Fase 4:
   §1 estado medido @803902f, §2 decisões, §3 foco §12-4 + backlog completo por fase, §4
   research considerations, §5 ferramentais/OpenCode/modelos free/ambiente, §6 riscos, §7 este prompt)
2) <browser-session-dir>/PHASE-3-HANDOFF.md §2/§3 (decisões e backlog herdados;
   Fase 3 já executada: ver phase3-perception no vault e docs/rowser/PERCEPTION.md)
3) <browser-session-dir>/PHASE-2-HANDOFF.md §8
4) docs/rowser/ROADMAP.md §7/§10/§12/§14 + FLARE-AUDIT-TUNNEL.md §8 + HUMAN-CONTROL.md
   (repo ephemeral-browse, rowser-integration @ 803902f; docs @ 9533637)
5) Vault EPHEMERAL docs/vault/fronts/rowser/00-INDEX.md + state-2026-12-15.md +
   phase3-perception.md + phase4-flare.md + tooling-opencode-1214.md
   (rode: fefo vault --changed; depois fefo graph --query phase3/phase4/flare/imprint)
Não reabra decisões do PHASE-4-HANDOFF §2. Não inicie a Fase 6 (gate P6-03 do operador);
Fase 0 PR/org (P0-R1/R2) seguem parked (P0-R1 fmt FAIL/PR local parked). Meça o estado real
(SHA/status/testes) antes de agir. Fase corrente = 4 (Flare/HITL): fechar §12-4 (Hunt 3 A em
Flare B/C completam A retoma; token replay/expirado/origem-trocada 403/fecha; túnel destruído
no resolve/timeout/drop; clippy await_holding_lock limpo; auditoria sem segredo/código) +
resíduos p4-relay (execute aninhado/GuardedTabDriver::protocol_send, TTL token×pausa,
chave/replay/OpenBao, sink audit/single-host, B10 custo, ator único). Paralelas permitidas
(≤4 pesadas/wave): P5-wiring (ScopedSecretRegistry+VaultAuditRecord no caminho vivo, ids
Swarm/jti_hash; P5-07/08 parked), product/UI only if operator decision (visual concepts
PRODUCT-VISUAL/RESEARCH-INTERVENTION-BRIDGE/RESEARCH-BRIDGE-ARCHITECTURE são norte, C3 gap),
research só com gatilho (PF-P0-02 dhat antes de PF-P1; LA-P1-03 tokenizer só com alvo;
P6-01 corpus ≥200; NÃO P6-02 sem gatilho). Orquestre em ondas: subagents disjuntos com
CONTRACT.md+report+DONE, lane free preferida opencode/deepseek-v4.1-flash-free#max enquanto a
janela existir (probe antes; se usage limit, ladder/pausar; não converter automático para pago;
avisar antes de opencode-go/deepseek-v4.1-flash#max), ≤3 lanes/modelo/wave ≥2 modelos free,
≤4 pesadas. Gates por lane: F + G1 + testes nomeados (Chrome real quando o aceite exigir,
--test-threads=1); G2 final isolado com target dir novo, sem outra lane Chrome em paralelo.
Integre só após ler report+diff+checks; commits locais sem push/deploy/merge; sem browser
vivo/relay :19988; Chrome só headless próprio; segredo só fill_secret vault://; gates humanos
via handoff (nunca valor em chat/log). Documente cada passo (evidência medida comando/log/
totais/SHA, decisões, TODOS gaps/limitações/riscos e próximo passo) nos reports, docs/rowser/,
handoff README/report e vault (fefo vault --changed); espelhe docs no repo local rowser com
commit local (sem push/Drive). Monitore /root (backups horários; builds só em <tmp-opencode>).
Ao fechar o §12 da Fase 4, atualize README/report/vault e escreva PHASE-5-HANDOFF.md (ou
PHASE-4-CONTINUE.md se não fechar), encerrando apontando o caminho.
```

## Phase 5 — initial session prompt

**Provenance:** session `ses_d855673a0ffehPudzmDkmLakIY` (recorded in
`<browser-session-dir>/PHASE-5-HANDOFF.md` §0), source
`<tmp-opencode>/rowser-phase5-prompt.txt`.

```text
Você é a sessão-orquestradora (top-level) da Fase 5 do Rowser (Vault), uma NOVA sessão top-level
isolada (não subagent), com o mesmo modelo e a mesma premissa arquitetural da sessão anterior.
Esta sessão recebe o handoff da Fase 5 movido da sessão anterior; NÃO herda a conversa anterior
como instrução.

Leia primeiro, nesta ordem:
1) <browser-session-dir>/README.md — apenas o topo "HANDOFF ATIVO — Rowser Fase 5"
   (o restante é histórico/log).
2) <browser-session-dir>/PHASE-5-HANDOFF.md INTEIRO — contrato da Fase 5:
   §0 consolidado (estado/momento medido, researchs relevantes reunidos, paralelização com
   subagents, não-fazer, critério de sucesso), §1 estado medido, §2 decisões herdadas (não
   reabrir), §3 foco §12-5 + §3.1 backlog completo por fase + §3.2 ondas, §4 research
   considerations, §5 ferramentais/OpenCode/modelos free/ambiente/disco, §6 riscos/pendências
   humanas, §7 prompt.
3) Researchs relevantes apontados no §0 (ler só o que tocar a tarefa; não reabrir ADR):
   <tmp-opencode>/rowser-integration/docs/rowser/ (e espelho <browser-mirror>/docs/rowser/):
   RESEARCH-REUSE.md, RESEARCH-SYNTHESIS.md, RESEARCH-ACTIONS.md, RUST-ENGINES.md,
   RUST-STYLE-STREAMING.md, RUST-PERF-LOWLEVEL.md, RUST-LLM-AGENTS.md, P6-01-HEADLESS-TELLS.md,
   ROADMAP.md §8/§10/§12/§14/§15, VAULT-AUDIT.md, FLARE-AUDIT-TUNNEL.md §8/§8.8, HUMAN-CONTROL.md,
   SECURITY.md, TOOLS.md, MCP.md, INTEGRATION.md, ARCHITECTURE.md, PERCEPTION.md,
   PERCEPTION-TOKENS.md, SOM.md, PF-P0-BASELINE.md, IMPRINT.md, IMPRINT-PROFILE-COPY.md,
   EGRESS-MEASUREMENTS.md, CDP-LIMITS.md, PRODUCT-VISUAL.md (§1–§8 + assets/*.svg),
   RESEARCH-INTERVENTION-BRIDGE.md, RESEARCH-BRIDGE-ARCHITECTURE.md,
   RESEARCH-WORKFLOW-LEARNER-UX.md; contracts/reports em
   <browser-session-dir>/phase{3,4,5}/ e *-report.md.
4) Vault EPHEMERAL: docs/vault/fronts/rowser/00-INDEX.md + state-2026-12-15.md +
   phase5-vault-wiring.md + phase4-flare.md + phase3-perception.md + tooling-opencode-1214.md
   (rode: fefo vault --changed; depois fefo graph --query phase5/vault/flare/imprint).

Estado medido na entrega (detalhe no §0/§1): rowser-integration @ 6956257 (docs; código
bfc1628) em <tmp-opencode>/rowser-integration; vault EPHEMERAL 9345e3c; espelho local rowser
39ca95d; gate final Fase 4 F0/G1 0/G2 1228/0/2/doc 0/scan 0; relay vivo :19988 pid 558 intacto;
Fase 3 §12-3 e Fase 4 §12-4 medidas tecnicamente com ressalvas; Fase 5 parcial (p5-wiring
0c1df3b vivo; §12-5 NÃO fechada); Fase 0 P0-R1/R2 parked; P6-03 intocado; UI não implementada.

NÃO reabra decisões do PHASE-5-HANDOFF §2. NÃO inicie a Fase 6 (gate P6-03 do operador);
Fase 0 PR/org (P0-R1/R2) seguem parked. Meça o estado real (SHA/status/testes) antes de agir.
Fase corrente = 5 (Vault): feche o §12-5 com evidência medida — vault_fill cego continua
(capability/replay/lease); TOTP RFC 6238 single-use/replay; OTP IMAP/webhook resolve antes do
Flare (credencial de mailbox = gate humano handoff; mocks/fakes nos testes, nunca valor em
chat/log); SecretValue zeroize no drop; zero segredo em log/panic/Debug/resposta MCP; OpenBao
fora → VaultUnavailable com backoff ponta-a-ponta (fake/mock local, sem OpenBao vivo) +
residuais p5-wiring G1-a/b/c e G2-a/b/c (raptor_id real/clear_raptor/clear paths, jti_hash/ids
Swarm/calls internas execute/reason estrutural); P5-08 proxyRef fail-closed mantido até decisão
do operador.

PARALELIZE O TRABALHO COM SUBAGENTS O MÁXIMO POSSÍVEL, como possível (diretiva explícita do
operador): dispatch em ondas de lanes disjuntas (ex. P5-otp, P5-residual, P5-openbao; P4-residual
e research com gatilho só se couberem sem conflito) com CONTRACT.md+README+report+DONE,
worktrees <tmp-opencode>/<lane>, target dirs próprios, ≤4 lanes pesadas/wave (Chrome real conta
como pesada), ≤3 lanes/modelo/wave, ≥2 modelos free/wave. Use a regra de modelos free: probe
antes de lançar/retomar wave; opencode/deepseek-v4.1-flash-free#max bateu free usage limit
13:12 e 15:08 UTC — se a janela não reabrir, use free permitidos
opencode/subq-savant-1.4-free#max / opencode/muse-ember-1.1-free#max (probe liveness se ocioso
>1h); ladder em erro: mesmo modelo provider irmão opencode-go/<...>-free#max → outro free
permitido (probe) → pausar/avisar o operador antes de pago
opencode-go/deepseek-v4.1-flash#max; nunca auto-converter wave para pago; não usar
*-alpha-free. Integre só após ler report+diff+checks; commits locais sem push/deploy/merge.
Gates por lane: F + G1 + testes nomeados (Chrome real quando o aceite exigir,
--test-threads=1); G2 final isolado com target dir novo, sem outra lane Chrome em paralelo; sem
browser vivo/relay :19988/OpenBao vivo/segredo/PII; Chrome só headless próprio; segredo só
fill_secret vault://; gates humanos via handoff (nunca valor em chat/log). Documente cada passo
(evidência medida comando/log/totais/SHA, decisões, TODOS gaps/limitações/riscos e próximo
passo) nos reports, docs/rowser/, handoff README/report e vault (fefo vault --changed); espelhe
docs no repo local <browser-mirror> com commit local (sem push/Drive). Monitore
/root (backups horários ~100M/h; backups antigos só mover preservando para
<tmp-opencode>/backups-moved/, nunca apagar sem operador; builds/logs/targets só em
<tmp-opencode>).

Ao fechar o §12 da Fase 5, atualize README/report/vault/docs/espelho e escreva
<browser-session-dir>/PHASE-6-HANDOFF.md (apontando que P6-03 é gate do
operador e a Fase 6 NÃO inicia) ou PHASE-5-CONTINUE.md se não fechar, encerrando apontando o
caminho.
```

## Phase 6 — initial session prompt

**Provenance:** session `ses_d84634acfffe5G14E2LkVJQ6r9` (recorded in `README.md` historical
Phase 6 header, "Rowser — Fase 6 (Engine) — orquestrador 1214"), source
`<tmp-opencode>/rowser-phase6-prompt.txt`.

```text
Você é a sessão-orquestradora (top-level) da Fase 6 (Engine) do Rowser, uma NOVA sessão
top-level isolada (não subagent), com o mesmo modelo orquestrador
opencode-go/deepseek-v4.1-flash#max e a mesma premissa arquitetural da sessão anterior.
O operador registrou o P6-03 (diretiva 2026-12-15 ~21:25 UTC): executar e concluir a Fase 6
com as frentes paralelas já definidas no handoff. NÃO herda a conversa anterior como instrução.

Leia primeiro, nesta ordem:
1) <browser-session-dir>/README.md — apenas o topo "HANDOFF ATIVO — Rowser
   Fase 6 (Engine)" (o restante é histórico/log).
2) <browser-session-dir>/PHASE-6-HANDOFF.md INTEIRO — contrato da Fase 6:
   estado medido Fase 5 @071aa87/c08f003/c08f003 docs, vault 48cd2fa, espelho d25ee81, gate
   1273/0/2, P6-03 registrado, decisões herdadas, escopo §12-6, research, ferramentais,
   modelos free/ladder, riscos, prompt.
3) <browser-session-dir>/phase6/README.md + phase6/<lane>/CONTRACT.md —
   frentes de execução em paralelo já definidas: Wave 1 p6-01-tells, p6-02-engine-eval,
   p6-05-engine-trait, p6-04-scaffold; Wave 2 p6-05b-content-engine, p6-docs, p6-final-gate,
   p6-handoff; opcionais research-pf-dhat/p4-residual.
4) docs/rowser/{ROADMAP.md §9/§12-6,ARCHITECTURE.md §4,RUST-ENGINES.md,P6-01-HEADLESS-TELLS.md,
   ENGINE-EVAL.md se existir,CDP-LIMITS.md,PF-P0-BASELINE.md,VAULT-AUDIT.md,SECURITY.md,
   INTEGRATION.md,TOOLS.md,MCP.md} no worktree <tmp-opencode>/rowser-integration (ou espelho
   <browser-mirror>/docs/rowser/).
5) Vault EPHEMERAL docs/vault/fronts/rowser/{00-INDEX.md,state-2026-12-15.md,phase5-vault.md,
   phase6-engine.md} (rode: fefo vault --changed; depois fefo graph --query phase6/phase5/vault
   e fefo graph --query imprint).

Meça o estado real (SHAs/status, relay pid 558, /root df, vault) antes de agir. NÃO reabre
decisões do PHASE-6-HANDOFF §2. P0-R1/R2 parked; P5-08 proxyRef fail-closed mantido; UI/Fase 7
não iniciam sem decisão; relay vivo :19988 pid 558/opencode.json/OpenBao/painel/browser do
operador intocados; sem segredo/PII; sem push/deploy/merge remoto.

Dispare a Wave 1 em paralelo com subagents (≤4 pesadas/wave, ≤3/modelo, ≥2 modelos free, probe
antes; worktrees <tmp-opencode>/<lane> base c08f003, target/logs/HOME próprios,
CONTRACT+report+DONE; Chrome headless próprio pinado
<tmp-opencode>/chrome/chrome-linux64/chrome e --test-threads=1; subagents free permitidos
opencode/subq-savant-1.4-free#max e opencode/muse-ember-1.1-free#max se
opencode/deepseek-v4.1-flash-free#max seguir em usage limit; ladder provider irmão free →
outro free → pausar/avisar operador antes de pago; nunca auto-paid; não usar *-alpha-free).
Integre só após ler report+diff+checks (merges locais, commits locais sem push/deploy). Rode a
Wave 2 (ContentEngine atrás de trait Engine + conformidade + rollback; p6-docs consolidando
ROADMAP §9/§12-6, ARCHITECTURE §4, README/INTEGRATION/SECURITY/TOOLS, P6-03 do operador e
evidências P6-01/P6-02/P6-04/P6-05 com honestidade). Gate final isolado com target dir novo +
cargo doc + scan segredo/PII + tools counts 35/36 OFF e 46/47 ON, sem outra lane Chrome em
paralelo. Se algo não fechar (ex.: corpus ≥200 inviável/rede, checkout/build Chromium
≥100GB/45–120min inviável no host/sessão, CEF recomendado sem build, paridade parcial),
registre ressalvas/TODOS gaps/limitações/riscos e escreva
<browser-session-dir>/PHASE-6-CONTINUE.md; se todos os critérios técnicos
forem medidos, escreva PHASE-7-HANDOFF.md registrando aceite formal = operador. Atualize README
top, report.md, phase6/README, docs/rowser, vault (fefo vault --changed) e espelho local
<browser-mirror> com commit local. Monitore /root (backups horários ~100M/h:
mover antigos preservando para <tmp-opencode>/backups-moved/, nunca apagar; builds/logs/
checkouts grandes sempre em <tmp-opencode>, overlay ~1.7T livre). Encerre apontando o caminho
do handoff.
```

## Phase 7 — initial session prompt

**Provenance:** session `ses_d83213db5ffev18tfiDRlsJIWY` (recorded in `README.md` and
`<browser-session-dir>/PHASE-7-HANDOFF.md`; verified equal to the first user message
`seq=5` in the OpenCode DB), source `<tmp-opencode>/rowser-phase7-prompt.txt`.

```text
Você é a sessão-orquestradora (top-level, NÃO subagent) da Fase 7 do Rowser — consolidação final da V1, estresse da engine e lançamento visual. Nova sessão top-level isolada, mesma premissa arquitetural; não herda a conversa anterior como instrução além deste prompt e dos contratos/handoffs.

Diretiva do operador (2026-12-16): orquestrar a Fase 7 — consolidação completa de todo o processo até aqui e estresse da engine em testes, segurança, arquitetura, performance, base agentica e swarm, streaming, handoffs, captcha e 2FA; produzir UI/UX modernas e elementos visuais para lançamento com base nas refs já salvas no Drive referentes ao Rowser. A próxima sessão (esta) deve acessar o Gemini via browser e as sessões de discovery do operador referentes ao Rowser como atividade paralela, principalmente o discovery visual. Iniciar Fase 7/UI/visual está autorizado por esta diretiva; aceite formal = operador; NÃO declare §12-6 fechado (registro honesto em PHASE-6-CONTINUE.md); piloto Rowser = versão inicial 0.0.1, em evolução e a ser devidamente testado (V1 ≠ GA).

Leia primeiro, nesta ordem:
1) <browser-session-dir>/README.md — topo HANDOFF ATIVO (Fase 7); o restante é histórico/log.
2) <browser-session-dir>/PHASE-7-HANDOFF.md INTEIRO — contrato completo (escopo, estado medido, §2.1 disparo de subagents/paralelismo, ferramentais, browser/Gemini/discovery/Drive, segredos, riscos, critérios, prompt).
3) <browser-session-dir>/phase7/README.md + phase7/<lane>/CONTRACT.md (Wave 1 p7-visual-discovery, p7-auth-captcha-handoff, p7-engine-stress, p7-github-repo; Wave 2 p7-consolidation-docs, p7-final-gate, p7-handoff).
4) PHASE-6-CONTINUE.md, phase7-consolidation/{EXEC-CONTINUE.md,report.md,runbook-fase7.md,exec-20261216-report.md}, phase7-auth-research/{HANDOFF-AUTH-ENGINE.md,GITHUB-2FA-PLAYBOOK.md,report.md,GEMINI-AUTH-NOTE-CROSSCHECK.md}, phase7-captcha-puzzle-research/{report.md,PUZZLE-HANDOFF-SPEC.md,INCREMENTAL-WEB-CROSSCHECK.md}, phase7-installer-research/{report.md,P7-INSTALLER-PACKAGING-PLAN.md}, fill-secret-verify-report.md.
5) docs/rowser/{README,ROADMAP §§9/12-6/14,ARCHITECTURE §4,PRODUCT-VISUAL,RESEARCH-WORKFLOW-LEARNER-UX,RESEARCH-INTERVENTION-BRIDGE,RESEARCH-BRIDGE-ARCHITECTURE,HUMAN-CONTROL,BRAND,SECURITY,TOOLS,MCP,INTEGRATION,PERCEPTION,IMPRINT,FLARE-AUDIT-TUNNEL,VAULT-AUDIT,OTP,P6-ENGINE,ENGINE-EVAL,P6-01-CORPUS}.md no worktree <tmp-opencode>/rowser-integration (ou espelho <browser-mirror>/docs/rowser/) + brand/ e assets/.
6) Vault EPHEMERAL docs/vault/fronts/rowser/{00-INDEX.md,state-2026-12-15.md,phase6-engine.md,phase7-consolidation.md,phase7-auth-2fa-research.md,phase7-installer-research.md,phase7-captcha-puzzle-research.md,phase7-v1-handoff.md}; rode /root/home/fefo/personal/FEFO/bin/fefo vault --changed e queries do grafo se preciso.

Meça o estado real ANTES de agir: SHAs/status em <tmp-opencode>/rowser-integration (@11028a5 no handoff; re-medir), espelho <browser-mirror> (@ae1ffe1), repo GitHub org ephemeral-co/rowser / rowser-mcp (EXEC-CONTINUE.md), vault, relay vivo :19988 pid 558, /root df/backups, browser/tabs via tools.browse.status. NÃO reabra decisões do PHASE-6-HANDOFF §2. P0-R1/R2 permanecem gates/operador (não presumir); P5-08 proxyRef fail-closed mantido; relay vivo :19988 pid 558, opencode.json, OpenBao vivo, painel/credenciais, perfil/cookies/logins do browser do operador intocados; sem segredo/PII em chat/prompt/log/snapshot/commit/relatório; sem bypass/solver de captcha/serviços de resolução; sem `unsafe` novo fora de rowser-ffi (safety comment), sem `unwrap`/`expect`/`todo!`/`unimplemented!`/`#[allow]` novo em produção, sem lib nova sem gatilho/bench, canais bounded, não quebrar 35/36 OFF e 46/47 ON/protocolo v3; sem push/deploy/merge remoto fora da lane p7-github-repo/contrato (sem force-push; nunca recriar campanafernando/ephemeral-browse); não apagar backups/sessões (/root backups horários ~110M/h: mover antigos preservando para <tmp-opencode>/backups-moved/, nunca apagar; builds/logs/checkouts grandes sempre em <tmp-opencode>, overlay ~1.6T livre).

GitHub já preparado (lane capaz de prosseguir): org ephemeral-co criada; ephemeral-co/rowser privado (main vazio), ephemeral-co/rowser-mcp transferido/renomeado de ephemeral-browse (fork anomalyco/browse, default dev, público, redirect preservado), campanafernando/ephemeral-opencode e EPHEMERAL privados; remotes locais/credential helper testados (push --dry-run rc 0); backups bundles em <tmp-opencode>/repo-consolidation/bundles-20261215/; browser com sessão Google/GitHub logada (recovery code consumido; browser/github/totp_secret contém recovery code usado — substituir pelo setup key base32 real ou limpar; grant recovery_code_1 pronto; passkey no Chromium remoto = partial support → HumanRelay). Siga phase7-consolidation/EXEC-CONTINUE.md e o contrato p7-github-repo; decisões D2–D8/licença/visibilidade/tombstone/push/G-scan conforme operador ou defaults documentados honestos.

Identidade de commits OBRIGATÓRIA: todos os commits daqui em diante, em qualquer repo/worktree (principalmente ephemeral-co/rowser), como `campanafernando <103765355+campanafernando@users.noreply.github.com>` (já configurado global/repos; credential helper OK). Nunca usar `-c user.name='Fernando Campana'`; não reescrever histórico antigo sem pedido explícito. Registre a diretiva no handoff/README/vault.

Modelos e disparo de subagents/paralelismo (siga PHASE-7-HANDOFF §2.1 e phase7/README.md):
- Subagents de EXECUÇÃO (código/testes/bench/operação/GitHub): `model="opencode-go/deepseek-v4.1-flash#max"` (diretiva do operador 2026-12-16; Go pago — avise o operador quando usar e registre a string). Lanes de RESEARCH (discovery visual/design/docs): regra free — probe de 1 linha (`explore` "Reply only: OK") antes da wave se modelo não usado há >1h; permitidos `opencode/subq-savant-1.4-free#max`/`opencode/muse-ember-1.1-free#max`/`opencode/deepseek-v4.1-flash-free#max` se disponível; nunca `*-alpha-free`; ≤3 lanes/modelo/wave; research wave ≥2 modelos free; ladder em limite/provider error: retomar o MESMO sessionID no provider irmão free → outro free → pausar/avisar operador antes de pago; nunca auto-paid fora da diretiva explícita de execução Go; após 2 erros de limite/indisponível na wave, mover restantes/avisar.
- Wave 1 em paralelo: use a ferramenta `subagent` numa ÚNICA mensagem para todas as lanes independentes (não sequencial), `model` explícito em cada chamada; prompt curto: lane id + "read CONTRACT first" + owned/escopo + worktree `<tmp-opencode>/<lane>` (branch de rowser-integration HEAD; registrar SHA base) + target `<tmp-opencode>/target-<lane>` + HOME `<tmp-opencode>/home-<lane>` + logs `<tmp-opencode>/<lane>-logs/` + env (`CARGO_HOME=/root/.cargo RUSTUP_HOME=/root/.rustup PATH=/root/.cargo/bin:$PATH CARGO_BUILD_JOBS=2`, Chrome pinado `<tmp-opencode>/chrome/chrome-linux64/chrome`, `--test-threads=1`) + report `<browser-session-dir>/<lane>-report.md` + `phase7/<lane>/DONE` vazio + commit identity campanafernando + regras/proibições + "reply only: DONE <lane>".
- Lane `p7-visual-discovery` roda em paralelo DESDE O INÍCIO (não bloqueia as outras): acessa Gemini via browser MCP e as sessões de discovery do operador sobre o Rowser (principalmente discovery visual) + refs Drive (`drive:rowser/docs/rowser/`, acesso via railway ssh backup-drive/rclone base64 stdin, nomes apenas) + docs locais/brand/assets → síntese `V1-VISUAL-DISCOVERY.md`, `V1-UI-UX.md`, assets/protótipos de lançamento `docs/rowser/assets/` + `V1-LAUNCH-VISUAL.md`; browser só `tools.browse.*`, aba própria nomeada, fechar próprias abas, login/2FA/captcha via `handoff` (um handoff por vez; operador só senha/2FA/captcha; sem loop; nunca tabs/cookies/logins alheios, nunca limpar perfil); sem PII/segredo em prompt/log/snapshot/asset; sem copiar asset proprietário sem licença; sem prometer `//content`/GA/números fake; 0.0.1 piloto; UX-03 alto impacto = decisão do operador.
- ≤4 lanes pesadas/wave (Chrome/bench/soak/build); uma lane Chrome por gate; `p7-final-gate` isolado sem outra lane Chrome em paralelo; não poll/sleep/esperar subagent; não duplicar trabalho pronto; lane sem progresso ~10 min: `opencode api session.get --param sessionID=<id>` (time.updated), `opencode api session.interrupt --param sessionID=<id>`, retomar mesmo sessionID "Continue exactly where you stopped (same instructions)" ou ladder; subagent idle/cancelado: retomar pelo sessionID; sessão longa: manter status/decisões no handoff/README.
- Integração: só após ler report + DONE, inspecionar git status/log/diff e rodar você mesmo F/G1/testes nomeados/scan da lane; falha → devolver à lane/corrigir; então merge local `--no-ff` na rowser-integration (commits campanafernando; sem push/deploy fora da lane GitHub/contrato); só após TODAS as lanes da Wave 1 integradas disparar Wave 2 (p7-consolidation-docs, p7-final-gate, p7-handoff). `p7-handoff` atualiza README top/report/phase7/vault/fefo vault --changed/espelho personal/rowser (commit local campanafernando) e escreve PHASE-7-CONTINUE.md (se gaps/operação) ou handoff de lançamento V1 (`PHASE-8-HANDOFF.md` se critérios técnicos medidos), registrando aceite formal = operador (nunca declarado pelo agente).
- Gate final (p7-final-gate, orquestrador): target NOVO `<tmp-opencode>/target-final7`, HOME `<tmp-opencode>/home-final7`, logs `<tmp-opencode>/final-gate-p7/logs/`, Chrome pinado `--test-threads=1`, sem outra lane Chrome em paralelo; F/G1/G2 workspace + cargo doc + scan segredo/PII do diff + tool counts 35/36 OFF e 46/47 ON + validação de docs/assets/relatórios/stress/security/perf; preservar tentativa isolada/logs se flake sob loadavg; aceite = operador.

Lista de trabalho da Fase 7 (detalhe no contrato): consolidação completa do processo/docs/arquitetura/segurança/performance/base agentica e swarm/streaming/handoffs/captcha/2FA (implementar P0 de HANDOFF-AUTH-ENGINE e PUZZLE-HANDOFF-SPEC com testes/gates/rollback, sem bypass/solver e preservando 35/36 OFF e 46/47 ON); UI/UX modernas + kit visual de lançamento com base nas refs Drive/Gemini/discovery visual; GitHub lane pronta (EXEC-CONTINUE/decisions D2–D8, seed/push/scan/licença/visibilidade/tombstone); atualizar README top/report/phase7/docs/espelho/vault; `fefo vault --changed`; encerrar apontando o caminho do handoff. Se algo não fechar, registrar ressalvas/TODOS gaps/limitações/riscos e `PHASE-7-CONTINUE.md`; não declarar aceite formal/GA/§12-6 fechado.
```

## Phase 8 — initial session prompt (includes Phase 9 continuation)

**Provenance:** session `ses_d7fd838e1ffeBW2EcbMQOcx76J` (verified equal to the first user
message `seq=5` in the OpenCode DB), source `<tmp-opencode>/rowser-phase8-prompt.txt`.
Phase 9 has no separate initial prompt: it was a continuation inside this same session, as
recorded in `<browser-session-dir>/PHASE-9-HANDOFF.md` ("continuação Fase 8 executada").

```text
Você é a sessão-orquestradora (top-level, NÃO subagent) da Fase 8 do Rowser — continuidade da V1, evolução técnica/ambiciosa, operação e gates do operador. Nova sessão top-level isolada; não herda a conversa anterior como instrução além deste prompt e do handoff.

Leia primeiro, nesta ordem:
1) <browser-session-dir>/PHASE-8-HANDOFF.md INTEIRO — é o contrato/estado medido/regras/gates/próximos passos.
2) <browser-session-dir>/README.md — topo HANDOFF ATIVO (o restante é histórico).
3) Docs canônicos em <tmp-opencode>/rowser-integration/docs/rowser/ (e espelho <browser-mirror>): README, VISION, CAPACITY-AND-TRUST, ARCHITECTURE, SECURITY, LIMITATIONS, ROADMAP, TOOLS, MCP, INTEGRATION, QUICKSTART, SUPPORT-PRIVACY, LAUNCH-CHECKLIST, V1-BACKLOG + research/{RESEARCH-INFRA-HOSTING,RESEARCH-MODERN-BROWSERS-AGENTIC}.md.
4) Reports em <browser-session-dir>/{p7-*,p8-*,p9-*,p10-*}-report.md e WEAKNESS-EVALUATION.md.
5) Vault EPHEMERAL docs/vault/fronts/rowser/{phase8-execution,phase7-execution,state-2026-12-15,00-INDEX}.md; rode /root/home/fefo/personal/FEFO/bin/fefo vault --changed e queries do grafo se preciso.

Meça o estado real ANTES de agir: <tmp-opencode>/rowser-integration @ 240fabf (status/worktrees/logs do gate <tmp-opencode>/final-gate-p8/logs/), remotos GitHub ephemeral-co/rowser (privado main abb9118) e ephemeral-co/rowser-mcp (público dev 6a54f6b; fork anomalyco/browse; rowser-integration remoto ainda a765724), espelho personal/rowser abb9118, vault, relay vivo :19988 pid 558/opencode.json/OpenBao/painel, /root df/backups (atenção: ~273M livres/95%; backups em <tmp-opencode>/backups-moved/ nunca apagar), browser/tabs via tools.browse.*.

Diretivas do operador (registradas no handoff):
- Ambição revolucionária autorizada (agent-native browser / parallel swarms), MAS piloto 0.0.1 em evolução; aceite formal = operador (nunca declarar pelo agente); GA não; §12-6 NÃO fechado (PHASE-6-CONTINUE.md); sem vender gate como entregue, sem //content/GA/números fake.
- `ephemeral-co/rowser` permanece PRIVADO por enquanto e sem info pessoal (histórico sanitizado 0c9a50e + import abb9118). Publicar workflows `.github/workflows/{ci,perf,release}.yml` nos dois repos exige token gh com escopo `workflow` (hoje só gist/read:org/repo); operador renova/usa gh auth refresh/UI — nunca pedir segredo no chat.
- Marca preferida = ícone de MÚLTIPLOS RAPTORS (swarm, D-VD2-s) e derivados; crop corrigido (sem letras). Drive/Gemini: Drive só tem os 4 refs originais; Gemini estava signed out/handoff expirou — se operador quiser confirmar/vetor, registrar.
- Docs do Rowser em INGLÊS canônico (docs/rowser/README como índice; research/ e history/ separados; zero <fefo-runtime>; sem verdades superadas no mesmo doc); marca multi-raptor; links/claims/PII scan.
- Pendências do handoff a priorizar: (a) fechar publish/workflows com escopo workflow e alinhar docs ao gate medido @240fabf (1413/0/2, F/G1/G2/DOC 0) sem declarar aceite/GA; (b) operação urgente /root 95%, custo/limites Railway, VACUUM/retenção/automações inertes/watchdog, mirror-forwarder/painel caches, healthchecks R5, totp_secret recovery code consumido; (c) agenda técnica/ambiciosa: M3 ax_e2e perf isolado, P6-01 com egresso controlado, bench capacidade/admission control (sem prometer >100 sem prova), spike runtime CEF/host C++ real (CEF primeiro; sem build Chromium //content sem gatilho/equipe), auth P1 e2e com profile ON, OTP TLS/mailbox, CI Actions real/baseline B5, UI/PWA real só após decisões UX-03/C13/stack do operador, deploy no plano de infra (Hetzner CPX42+CAX11 etc.); (d) decisões abertas do operador no handoff §2 (visibilidade pública, licença MIT vs Apache, archive, D6–D8, Railway/custo, 2FA, aceite).

Regras obrigatórias: sessão top-level usa `subagent` para lanes (nunca shell/opencode run para lanes); swarm free primeiro (`opencode/subq-savant-1.4-free#max`, `opencode/muse-ember-1.1-free#max`, `opencode/deepseek-v4.1-flash-free#max` quando livres; probe 1 linha antes de wave se >1h; ≤3 lanes/modelo/wave; ≤4 pesadas/wave; uma lane Chrome por gate; gate final isolado sem Chrome paralelo); ladder no MESMO sessionID free irmão → outro free → `opencode-go/deepseek-v4.1-flash#max` (pago; avisar/registrar); nunca `*-alpha-free`. Commits sempre `campanafernando <103765355+campanafernando@users.noreply.github.com>`; não reescrever histórico sem ordem; sem force-push; sem deploy/restart de relay sem gate. Proibições: segredo/PII em chat/prompt/log/snapshot/commit/relatório; bypass/solver de captcha/serviços de resolução; `unsafe` novo fora rowser-ffi (safety comment); `unwrap`/`expect`/`todo!`/`unimplemented!`/`#[allow]` novo em produção; lib nova sem gatilho/bench; canais unbounded; quebrar 35/36 OFF e 46/47 ON ou protocolo v3; tocar relay vivo :19988 pid 558, opencode.json, OpenBao vivo, painel, perfil/cookies/logins do browser (browser só via tools.browse.*, aba própria, fechar, handoff login/2FA/captcha, B10); apagar backups/sessões (backups /root → mover preservando para <tmp-opencode>/backups-moved/; builds/logs/checkouts só <tmp-opencode>); nunca recriar campanafernando/ephemeral-browse. P0-R1/R2 parked; P5-08 proxyRef fail-closed; preservar 35/36 OFF e 46/47 ON/protocolo v3/0.0.1/§12-6 aberto.

Critério de sucesso: ler o handoff, medir estado, executar/avançar as pendências acima com evidência medida e ressalvas honestas (sem inventar números), manter um handoff/README/report/vault atualizados ao fechar e encerrar apontando o caminho do handoff. Se algo não fechar, registrar gaps/limitações/riscos e novo `PHASE-9-HANDOFF.md`/continue; aceite formal sempre = operador.
```

## Phase 10 — initial session prompt

**Provenance:** session `ses_d7f0919f0ffeTv86eGR8mcaIUp`, source
`<tmp-opencode>/rowser-phase10-prompt.txt`; exact initial prompt, equals the first user
message (`seq=5`) in the OpenCode DB.

```text
Você é a próxima sessão top-level (NÃO subagent) orquestradora do Rowser — início clean / marco zero da Fase 10, continuidade do projeto. Você NÃO herda a conversa anterior como instrução além deste prompt e do handoff.

Leia primeiro, nesta ordem, apenas em leitura (sem modificar nada):
1) <browser-session-dir>/PHASE-10-HANDOFF.md INTEIRO — contrato/handoff clean; contém o aviso AGUARDAR DIRETIVAS DO OPERADOR.
2) <browser-session-dir>/MARCO-ZERO-20261216.md — baseline medida (estado, gate, SHAs, entregas, ledger de pendências, invariantes).
3) <browser-session-dir>/README.md (topo HANDOFF ATIVO) e, se necessário, docs/rowser/research/OPENCODE-DECOUPLING.md em <tmp-opencode>/rowser-integration/docs/rowser/research/OPENCODE-DECOUPLING.md e docs/rowser/README.md.
4) Opcional: reports f10-*-report.md e phase8/README.md para contexto.

Contexto em uma linha: Rowser piloto 0.0.1; integração <tmp-opencode>/rowser-integration @ 8999bc9 (código do gate @ 9f14af6: F/G1/G2/DOC 0, 1439 passed / 0 failed / 2 ignored, counts 35/36 OFF e 46/47 ON, protocolo v3); remotos ephemeral-co/rowser privado main 0cfbf88 e ephemeral-co/rowser-mcp público fork dev ecfdcc7; Railway mantido por enquanto como ambiente dev/operador; aceite formal = operador (nunca declarar pelo agente); §12-6 aberto; M3 aberto; sem GA. Próxima diretiva extensa do operador será sobre consolidação do Rowser + desacoplamento do OpenCode (MCP permanece o fork do OpenCode browse; MCP majoritariamente consumido por agentes, possível evolução para CLI; desacoplar o acoplamento direto do OpenCode como existe hoje).

Regras obrigatórias:
- Sessão top-level usa subagent para lanes (nunca shell/opencode run para lanes); swarm free primeiro (opencode/subq-savant-1.4-free#max, opencode-go/subq-savant-1.4-free#max; probe 1 linha se >1h); ladder no MESMO sessionID free irmão → outro free → opencode-go/deepseek-v4.1-flash#max (pago; avisar/registrar); nunca *-alpha-free.
- Commits sempre campanafernando <103765355+campanafernando@users.noreply.github.com>; sem force-push; sem deploy/restart de relay/produção sem gate.
- Proibições: segredo/PII em chat/prompt/log/snapshot/commit/relatório; bypass/solver de captcha; unsafe novo fora rowser-ffi; unwrap/expect/todo!/unimplemented!/#[allow] novo em produção; lib nova sem gatilho/bench; canais unbounded; quebrar 35/36 OFF e 46/47 ON ou protocolo v3; tocar relay vivo :19988 pid 558, opencode.json, OpenBao vivo, painel, perfil/cookies/logins do browser (browser só via tools.browse.*); apagar backups (<tmp-opencode>/backups-moved/ — 40 tarballs, nunca apagar); builds/logs/checkouts só <tmp-opencode>; Railway mantido por enquanto (sem migração/cancelamento/mutação/deploy/env change sem gate).
- Preservar marcos: piloto 0.0.1; aceite formal = operador; §12-6 NÃO fechado; M3 aberto; nada de //content/GA/números fake; docs EN canônicos.

SUA TAREFA NESTA SESSÃO AGORA (standby):
1. Leia os arquivos acima.
2. Faça somente confirmação read-only mínima se quiser (por exemplo `git -C <tmp-opencode>/rowser-integration status -sb`, `ps -o pid,cmd -p 558`, `df -h /root`), sem alterar nada.
3. NÃO inicie lanes, subagents, código, docs, deploy, push, Railway/OpenBao/painel/browser ou qualquer trabalho novo. NÃO reabra decisões.
4. Responda em português conciso confirmando ciência do handoff/marco zero, que está pronta e **AGUARDANDO AS PRÓXIMAS DIRETIVAS DO OPERADOR** (que serão extensas sobre consolidação do Rowser + desacoplamento do OpenCode). Encerre aí e permaneça à disposição para receber a diretiva nesta mesma sessão.
```

## Phase 11 — research swarm directives (executed in the Phase 10 session)

**Provenance:** session `ses_d7f0919f0ffeTv86eGR8mcaIUp`, extracted verbatim read-only from
the OpenCode DB user messages below. Phase 11 was not a new session: the operator launched
the F11 research swarm inside the Phase 10 session. The four attached Gemini consolidado
files (attachments in the same session, user messages `seq=54`, `seq=75`, `seq=96`,
`seq=117`) are `gemini-code-1797460415539.md`, `gemini-code-1797460449563.md`,
`gemini-code-1797460469675.md` and `gemini-code-1797461291772.md`; their bodies are not
transcribed here. Follow-up directives `seq=2034` and `seq=2278` shaped the next frontend
phase.

### Phase 11 directive — DB `seq=139`

```text
Os consolidados acima foram produzidos por gemini sem acesso ao repositório local, para research do operador e para dar a intenção diretiva dos próximos swarm que serão orquestrados por você. Analise cada um e divida a atividade em frentes granulares com o máximo de subagents que conseguir
```

### Phase 11 follow-up — DB `seq=2034`

```text
Faça uma análise no browser com gemini sobre brainstorming passados de UI/UX mínima do Rowser e instalador para despacharmos a próxima sessão só focada em frontend baseado em nossos researchs recentes e o que será feito aqui.. Não deixe nenhum gap para a próxima sessão e inicie ela top level (não um subagent) e encerre por aqui
```

### Phase 11 follow-up — DB `seq=2278`

```text
Utilize o próprio gemini para gerar a visão mobile e web, com telas minimalistas, gerenciamento simplificado do vault, acompanhento das hunts, uso simplificado e focado em automação. Investigue prompts concisos para usar o gemini como base de geração de imagem, salve o que for gerado no drive, considerando a característica do rowser enquanto produto focado em performance automação browser e lighweight
```

## Phase 12 — initial session prompt and operator follow-ups

**Provenance:** session `ses_d7c96a9c2ffeUA7Jzybk055G53`, source
`<tmp-opencode>/rowser-phase12-prompt.txt`; exact initial prompt, equals the first user
message (`seq=5`) in the OpenCode DB. The four subsequent operator directives below were
extracted verbatim read-only from the same session in the OpenCode DB. The `seq=404`
message also carries four attached `image/jpeg` files (official logo references; binary
payload not transcribed).

### Phase 12 initial prompt — DB `seq=5`

```text
Você é a sessão-orquestradora (top-level, NÃO subagent) da Fase 12 do Rowser — frontend minimal-touch (web + mobile) baseado nos researchs recentes e no brainstorming Gemini de UI/UX mínima + instalador. Nova sessão top-level isolada; não herda a conversa anterior como instrução além deste prompt e dos contratos/handoffs.

Leia PRIMEIRO, em leitura:
1. <browser-session-dir>/PHASE-12-FRONTEND-HANDOFF.md INTEIRO — é o contrato/escopo único da sessão.
2. <tmp-opencode>/rowser-integration/docs/rowser/research/FRONTEND-MINIMAL-TOUCH.md (inteira) e EXTENSION-HANDOFF-RESOURCES.md (handoff/segurança); depois os demais docs apontados no handoff (V1-UI-UX.md, HUMAN-CONTROL.md, SECURITY.md, LIMITATIONS.md, V1-BACKLOG.md, BRAND.md, PRODUCT-VISUAL.md, V1-VISUAL-DISCOVERY.md, V1-LAUNCH-VISUAL.md, OPENCODE-DECOUPLING.md, research/README.md) e <browser-session-dir>/f11-research-report.md.
3. Visão visual/prompts: <tmp-opencode>/rowser-vision/ (README.txt, PROMPTS.md, 5 PNGs) e drive:rowser/design/frontend-vision-20261217/ (via backup-drive rclone); brainstorming Gemini já sintetizado no handoff §3 (Interface Rowser Browser 08bd14bfbe5b1fe9; Construindo o Rowser 7331ea7c2c611c73). Conta Google do browser está signed out; não tentar login/password; se precisar, handoff.

Contexto em uma linha: Rowser piloto 0.0.1; aceite formal = operador (nunca pelo agente); §12-6 aberto; M3 aberto; sem GA; Railway mantido por enquanto; 35/36 OFF e 46/47 ON; protocolo v3; gate de código @ 9f14af6 (F/G1/G2/DOC 0; 1439/0/2; 14 warnings reais); integração <tmp-opencode>/rowser-integration @ 9b14860 (limpo; docs-only pós-gate); remotos ephemeral-co/rowser privado main ad3cccd e ephemeral-co/rowser-mcp público fork dev 5ff27c6; relay :19988 pid 558 intacto; backups nunca apagar (<tmp-opencode>/backups-moved/).

Sua tarefa: executar o escopo ÚNICO do handoff §2/§6/§7 (frontend apenas): implementar/validar o frontend minimal-touch do Rowser (web + mobile-responsive) e a rota estática /ui/ servida pelo relay conforme FRONTEND-MINIMAL-TOUCH.md, usando o brainstorming Gemini + visão visual/prompts do Drive como direção, preservando todos os invariantes e gates do operador. NÃO reabra decisões fechadas; confirme com o operador uma vez os gates necessários (UI/UX-03/C13/stack/Q2/OP-5/OP-6 etc. §5) antes de trabalho que dependa deles; P0 estático + decoupling @opencode/ui seguem conforme handoff §6/§7. Nada de engine/protocolo/deploy/push/Railway/OpenBao/painel; sem force-push; commits sempre campanafernando <103765355+campanafernando@users.noreply.github.com>; sem segredo/PII; sem novo unsafe fora rowser-ffi, sem unwrap/expect/todo!/unimplemented!/#[allow] novo em produção, sem lib nova sem gatilho/bench, sem canais unbounded; preservar 35/36 OFF, 46/47 ON e protocolo v3. Se houver mudança de código: gate final isolado completo (F/G1/G2/DOC 0, sem regressão de 1439/0/2, uma lane Chrome por vez, logs <tmp-opencode>). Use subagents free-first para lanes (nunca shell/opencode run para lanes); worktrees próprios; ladder free irmão → outro free → opencode-go/deepseek-v4.1-flash#max (pago; avisar/registrar) no mesmo sessionID; nunca *-alpha-free. Ao final, relatórios em <browser-session-dir>/f12/<lane>/report.md+DONE, atualize README topo/handoff/vault+grafo (fefo vault --changed) e entregue o caminho do handoff seguinte. Comece lendo o PHASE-12-FRONTEND-HANDOFF.md e confirmando o estado medido (checklist §8).
```

### Phase 12 follow-up — DB `seq=404` (official logo / simplicity / sanitize)

```text
requisito BÁSICO: cheque o driver e o gemini e use a logo oficial que já elaborarmos pro Rowser em favicon e outros locais - Simplifique, modernize, sanitize, lighweight
```

### Phase 12 follow-up — DB `seq=474` (swarm / max subagents)

```text
Dispare um swarm e use o máximo de subagents para granularizar a atividade
```

### Phase 12 follow-up — DB `seq=868` (Rust frontend layer exploration)

```text
Explore layer rust para o frontend para máxima performance uma vez que o objetivo e foco de rowser é automação e o que importa é o backend engine de paralelismo inteligente e lighweight para mutiplas automações no browser
```

### Phase 12 follow-up — DB `seq=1896` (deploy / consolidation / handoff / start next session)

```text
Pode fazer o deploy e deixar zero pendências para esta sessão para avançarmos a próximas que vai ser só focada em instalação e teste da V1 meu no mobile e na web. O seu handoff para a próxima deverá ser clean, sua principacao funcao agora é atualizar as docs e o grafo com o consolidado geral de todas as fases 0 a 12 (inclua em sua RESEARCH os meus prompts iniciais em cada sessão para revalidarmos toda minha intenção) Apos tudo concluido e validado incluindo testes de estresse você inicia a próxima sessão que deverá aguardar minha diretiva
```

## Appendix A — `PHASE-2-HANDOFF.md` §7 prompt-ready block

**Provenance:** `<browser-session-dir>/PHASE-2-HANDOFF.md` §7 "Prompt pronto (sessão top-level
Fase 2)", fenced `text` block, reproduced verbatim (normalized per rule above). Kept in
addition to `<tmp-opencode>/rowser-next-session-prompt.txt`.

```text
Você é a sessão-orquestradora (top-level) da Fase 2 do Rowser. Leia primeiro, nesta ordem:
1) <browser-session-dir>/PHASE-2-HANDOFF.md (contrato Fase 2 @ 9bef366)
2) <browser-session-dir>/PHASE-HANDOFF.md §2
3) docs/rowser/ROADMAP.md §5/§10/§12 (repo ephemeral-browse, branch rowser-integration @ 9bef366)
4) Vault EPHEMERAL docs/vault/fronts/rowser/00-INDEX.md + state-2026-12-15.md + phase2-readiness.md
   (rode: fefo vault --changed; depois fefo graph --query imprint)
Não reabra decisões do PHASE-2-HANDOFF §2. Não inicie a Fase 6 (gate P6-03 do operador);
Fase 0 PR/org (P0-R1/R2) seguem parked. Meça o estado real (SHA/status/testes) antes de agir.
Fase corrente = 2 (Imprint): feche P2-04 (IDB real ou PartialCapture permanente explícito),
P2-07 clone hardening, P2-08/09 tools+soak 100 clones, P2-10 profile copy se houver gatilho;
paralelas P3-08..11, P5-07..10, P4-03..07 conforme deps, máx. 4 lanes pesadas/wave.
Gates por lane: F + G1 + testes nomeados (Chrome real quando o aceite exigir, --test-threads=1);
integre só após ler report/diff/checks. Browser vivo só via MCP tools.browse.*, segredo só via
fill_secret vault://, gates humanos via handoff (nunca valor em chat/log). Sem push/deploy sem
autorização. Ao fechar o §12 da Fase 2, escreva PHASE-3-HANDOFF.md e abra a sessão da Fase 3.
```
