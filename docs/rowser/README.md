# Rowser docs — índice

> Índice curto de `docs/rowser/`. PT-BR; ids EN. Sem segredo/PII.
> Estado medido 2026-12-15 (código Fase 4 @ `bfc1628`; Fase 5 @ `071aa87`, docs consolidados;
> Fase 6 Wave 1 @ `b6398f3` + `p6-05b` @ `2716885` integradas): Fase 3 preservada com critérios §12-3 medidos tecnicamente; **Fase 4 com
> §12-4 medido tecnicamente com ressalvas (aceite formal = operador)**; **Fase 5 com §12-5
> medido tecnicamente com ressalvas (aceite formal = operador; OTP crate-level com mailbox
> parked)**; fases 0/4/5 **não** declaradas fechadas; **Fase 6 ativa por diretiva registrada
> do operador (P6-03, 2026-12-15 ~21:25 UTC), §12-6 NÃO fechado** (`p6-05b` integrada
> @ `2716885`: paridade de contrato/rollback sobre host double, sem host real) —
> ver [`P6-ENGINE.md`](P6-ENGINE.md). Flag Rowser OFF preserva
> 35 tools MCP / protocolo v3 (35/36 OFF e 46/47 ON intactas).
> Gate final Fase 4 @ `bfc1628`: F 0; G1 0; G2 **1228 passed / 0 failed / 2 ignored** (91 binários +
> 14 doc-tests; Chrome pinado, `--test-threads=1`); `cargo doc` 0 (11 warnings pré-existentes);
> scan segredo/PII 0 hits reais; logs `/tmp/opencode/final-gate-p4/logs/`.
> Gate final Fase 5 @ `071aa87`: F 0; G1 workspace 0; G2 **1273 passed / 0 failed / 2 ignored**
> (97 binários + 14 doc-tests; +45 vs Fase 4; Chrome pinado, `--test-threads=1`); `cargo doc` 0
> (13 warnings: 11 pré-existentes + 2 links privados novos em `browse-core`); scan segredo/PII
> 0 hits reais; logs `/tmp/opencode/final-gate-p5/logs/` (attempt 1 com flake de timing em
> `browse-capture`/`live_capture_tools` preservado em `logs-attempt1/`; retry isolado 1/0).

## Núcleo

- [`ARCHITECTURE.md`](ARCHITECTURE.md) — arquitetura real, gap vs spec Gemini, fases 0–6 e decisões.
- [`MCP.md`](MCP.md) — superfície MCP (35/36 OFF; 46/47 ON) e taxonomia Swarm.
- [`SECURITY.md`](SECURITY.md) — garantias de segredo, anti-egresso, AX/SoM, HumanControl e gaps.
- [`TOOLS.md`](TOOLS.md) — contrato das 9 tools-alvo + `destroy_raptor`, `vault_totp`,
  `human_control`, `screenshot{som}`.
- [`INTEGRATION.md`](INTEGRATION.md) — integração atrás da flag: habilitar, contratos, pendências.
- [`ROADMAP.md`](ROADMAP.md) — status por fase, backlog P0–P6, §12 avaliação honesta, fase 7 e
  produto visual (§15).

## Percepção (Fase 3)

- [`PERCEPTION.md`](PERCEPTION.md) — **consolidado da Fase 3**: contrato `ax_snapshot`/`act`/SoM,
  segurança, medições §12-3, status P4/P5/research, gaps e próximo passo.
- [`SOM.md`](SOM.md) — Set-of-Mark sob demanda em `screenshot{som:true}` (P3-08), B10 e limites.
- [`PERCEPTION-TOKENS.md`](PERCEPTION-TOKENS.md) — corpus real de 12 páginas, tokenizers,
  mediana 92,30% (`o200k`, alvo provisório), erro do `chars/4` e gatilho LA-P1-03.

## Segredos, Vault e auditoria

- [`VAULT-AUDIT.md`](VAULT-AUDIT.md) — P5-09 registry escopado com zeroize + P5-10 audit de
  campos fechados, **ligados no caminho vivo** (`0c1df3b`) e residuais **G1/G2 fechados com
  limites** (`eb72999`); OTP e OpenBao resolver no §4.
- [`OTP.md`](OTP.md) — P5-07 OTP IMAP/webhook e resolução antes do Flare (crate-level; mailbox
  real = `handoff`; wiring no relay pendente).
- [`IMPRINT.md`](IMPRINT.md) · [`IMPRINT-PROFILE-COPY.md`](IMPRINT-PROFILE-COPY.md) — Imprint
  cifrado, `PartialCapture` de IndexedDB e profile-copy.

## Humano no loop e stream

- [`HUMAN-CONTROL.md`](HUMAN-CONTROL.md) — contrato de produto/UX do controle humano nativo.
- [`STREAM-RESEARCH.md`](STREAM-RESEARCH.md) — transporte, medições e ADRs.
- [`FLARE-AUDIT-TUNNEL.md`](FLARE-AUDIT-TUNNEL.md) — túnel/auditoria/concorrência do Flare,
  gaps de relay fechados na lane `p4-relay` (§8) e gate no driver/TTL renewal/reconciliação nas
  lanes `p4-core`/`p4-acceptance` (§8.8).

## Engenharia de base e pesquisa

- [`CDP-LIMITS.md`](CDP-LIMITS.md) — limites medidos do relay/extensão (`chrome.debugger`).
- [`EGRESS-MEASUREMENTS.md`](EGRESS-MEASUREMENTS.md) — egresso, bypass, WebRTC, DNS e 407.
- [`P6-01-HEADLESS-TELLS.md`](P6-01-HEADLESS-TELLS.md) · [`PF-P0-BASELINE.md`](PF-P0-BASELINE.md) —
  tells de headless (baseline de 1 host) e baseline PF-P0-01/PF-P0-02 (dhat bloqueado).
- [`P6-ENGINE.md`](P6-ENGINE.md) — **consolidado da Fase 6 (Wave 1 + `p6-05b` @ `2716885`)**:
  P6-03 registrado (diretiva do operador, não aceite formal), P6-01/P6-02/P6-04/P6-05
  medidos com ressalvas, `ContentEngine` sobre host JSONL com paridade de contrato/
  rollback sobre double (sem host real), tabela honesta do §12-6 (**não fechado**).
- [`P6-01-CORPUS.md`](P6-01-CORPUS.md) — corpus de **216 sessões** (40,1% bloqueado,
  atribuição a tells não provada) e capacidade Raptors/host (teto de pids ~6;
  por memória 22–81).
- [`ENGINE-EVAL.md`](ENGINE-EVAL.md) — P6-02 CEF vs `//content`: CEF prebuilt
  `156.0.35+…8078.149` **medido e recomendado** (não preterido; sem runtime,
  sem build CMake no host, sem checkout Chromium).
- [`RESEARCH-ACTIONS.md`](RESEARCH-ACTIONS.md) · [`RESEARCH-REUSE.md`](RESEARCH-REUSE.md) ·
  [`RESEARCH-SYNTHESIS.md`](RESEARCH-SYNTHESIS.md) — backlog `RA-*`/`PF-*`/`LA-*`, reuso por fase
  e síntese/ADRs.
- [`RESEARCH-BRIDGE-ARCHITECTURE.md`](RESEARCH-BRIDGE-ARCHITECTURE.md) ·
  [`RESEARCH-INTERVENTION-BRIDGE.md`](RESEARCH-INTERVENTION-BRIDGE.md) — pesquisa da ponte de
  intervenção humana mínima (architecture + wireframe).
- [`RESEARCH-WORKFLOW-LEARNER-UX.md`](RESEARCH-WORKFLOW-LEARNER-UX.md) — research workflow
  Rust × automação × UI/UX para leigos: tradução determinística de estados, alto impacto
  (gap UX-03), fila anti-fadiga, handoff/retorno, escala honesta, UX-01..07.
- [`RUST-ENGINES.md`](RUST-ENGINES.md) · [`RUST-STYLE-STREAMING.md`](RUST-STYLE-STREAMING.md) ·
  [`RUST-PERF-LOWLEVEL.md`](RUST-PERF-LOWLEVEL.md) · [`RUST-LLM-AGENTS.md`](RUST-LLM-AGENTS.md) —
  pesquisas consolidadas (engines, style/streaming, perf/low-level, LLM/agents/MCP).

## Produto e marca

- [`PRODUCT-VISUAL.md`](PRODUCT-VISUAL.md) — conceito visual e intenção de produto (norte; UI
  ainda não implementada); §8 desktop/web com correções C9–C15; wireframes em
  `assets/product-visual-wireframe.svg` (mobile) e `assets/product-visual-desktop-wireframe.svg`
  (desktop/web).
- [`BRAND.md`](BRAND.md) — marca, paleta, tom e glossário.
