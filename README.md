# Rowser (`rowser`)

![Rowser](brand/logo-raptor.jpg)

**Browser dedicado para agents** — control plane em Rust, zero-trust (`vault://`) e intervenção
humana mínima (Flare). Org: **ephemeral.co** · docs: <https://rowser.ephemeral.co> · Fase **0.4.0**.

Paleta oficial: `#0F172A` Core (deep slate) · `#D9531E` Burnt Rust (accent) · `#475569` Secondary
Slate · `#94A3B8` Structural Neutral. Material visual original em [`brand/`](brand/)
(não redesenhado; ver [`brand/BRAND.md`](brand/BRAND.md)).

> **Realidade da Fase 0:** este repositório é o control plane Rust (MCP/relay/CLI) que dirige
> Chrome-family via extensão (protocolo v3) e Firefox-family via WebDriver BiDi (beta). **Não é**
> embedder `//content` do Chromium. O binário é `rowser` (alias `ephemeral-browse`); os crates
> internos continuam `browse-*` para preservar o merges com o upstream `anomalyco/browse` (MIT).

---

## O que já funciona

- **CLI + MCP server** (`rowser mcp` / `rowser mcp serve`): 35 tools MCP com Labs off
  (`pdf` é Labs; 36 registradas), superfícies `plain` (OpenCode) e `execute` (outros clientes).
- **Relay** (`rowser serve`, HTTP/WS em `127.0.0.1:19988` + fallbacks) que fala com a extensão do
  Chrome (protocolo v3) e com Firefox via WebDriver BiDi.
- **Segredos cegos**: `fill_secret` / `vault_fill` com ref `vault://browser/<mídia>/<campo>`,
  capability HMAC v1, bind `ref/origin/tab/fh`, replay cache, lease opt-in e guardas de egresso.
- **HITL**: `handoff` (pausa por aba) + `hitl` (rect/crop/clique) + stream atual.
  **HumanControl nativo** (crate `rowser-stream`, mergeado na integração @ `3cc43c1`;
  P1 `86833c0` sobre o P0 `1abf27f`): take over/release, input CDP completo com pump
  coalescido (p95 medido 54–71 ms, assert ≤250 ms), graça de desconexão
  (`human_disconnected`/resume), pixel-crop e webhook; a tool `human_control` existe no relay
  atrás da flag Rowser, sem deploy e sem mudar as 35 tools/protocolo v3 com a flag OFF — ver
  [`docs/rowser/HUMAN-CONTROL.md`](docs/rowser/HUMAN-CONTROL.md).
- **Isolamento de updates**: o updater **não** consulta o serviço upstream (`anoma.ly` /
  `@opencode/browse`) por padrão. Só há update se `OPENCODE_BROWSER_RELEASE_SERVICE` apontar para um
  serviço Rowser explícito.

## Rowser tools (flag)

Tools Rowser opt-in atrás de flag (**default OFF**; sem a flag a superfície fica
nas 35 tools MCP com Labs off / 36 registradas):

```bash
OPENCODE_BROWSER_ROWSER_TOOLS=1   # ou ROWSER_TOOLS=1
rowser serve                      # relay com spawn_raptor, ax_snapshot, act, hunt, imprint, flare, human_control, vault_fill, vault_totp…
```

Com a flag: 11 tools Rowser (10 do relay — `spawn_raptor`, `destroy_raptor`, `ax_snapshot`,
`act`, `imprint_save`, `imprint_clone`, `request_flare`, `vault_fill`, `hunt`, `human_control`
— + `vault_totp` da página) → relay 6+10=16, página 18+1=19, capture 11, `execute` 1:
**47 registradas / 46 com Labs off** — **medidos** via `tools/list` real (MCP stdio
`--tools all` + extensão fake, LA-P0-04 `c00ac0f`: OFF 35/36, ON 46/47 Labs off/on;
superfície `plain` do OpenCode tem menos, não medida). `hunt` (P1-09; arg `supervise` default `true` só
em `collectAll`) spawna Raptors paralelos validados
antes de disparar, sem `eval`/JS/`steps`; `human_control` pede takeover de uma aba Raptor.
`vault_totp` preenche um código
TOTP RFC 6238 a partir de uma seed no cofre, com a mesma resolução cega do
`fill_secret` (saída `[hidden: 6 characters]`). `human_control` faz takeover nativo de uma
aba Raptor e devolve só metadata: o token vai out-of-band, nunca na saída do tool.

Detalhes, contratos e limites honestos em
[`docs/rowser/INTEGRATION.md`](docs/rowser/INTEGRATION.md).

## Instalação e uso (Fase 0)

Requisitos: Rust estável (edition 2024), Node 22+ para a extensão/CLI TS legado. Chrome real para os
testes de integração (`BROWSE_TEST_CHROME`).

```bash
# build + testes
cd rust
cargo build --workspace --locked
BROWSE_TEST_CHROME=/caminho/para/chrome cargo test --workspace --locked -- --test-threads=1

# CLI
./target/debug/rowser --version          # 0.4.0
./target/debug/rowser --help
./target/debug/rowser mcp serve          # stdio MCP (mesmo comportamento de `mcp`)
./target/debug/rowser serve              # relay em primeiro plano
./target/debug/rowser status
```

`ephemeral-browse` é o alias de compatibilidade (`[[bin]]` separado com o mesmo código). Variáveis
de ambiente, diretórios de estado (`~/.local/share/browse`, etc.) e protocolo v3 continuam
`OPENCODE_BROWSER_*` / inalterados na Fase 0. A chave MCP `browse` no `opencode.json` não muda.

### Exemplo mínimo de agente

```text
navigate({ url: "https://example.com" })
snapshot({ tab: 12 })
vault_fill({ tab: 12, secret_ref: "vault://browser/media/password", selector: "#password" })
handoff({ tab: 12, message: "Resolva o captcha e clique em Continue" })
```

## Taxonomia Swarm

| Nome | Papel |
|---|---|
| **Pack** | Control plane Rust (relay/CLI/MCP, registry de abas, futuros fila/scheduler/gRPC/UDS). |
| **Raptor** | Sessão/aba efêmera isolada (hoje: aba no perfil via extensão; alvo fase 1: `BrowserContext`/processo). |
| **Hunt** | Onda paralela sincronizada de N Raptors com barreira e telemetria. |
| **Flank** | Isolamento de rede/identidade por Raptor (proxy, timezone, locale, viewport, coerência de fingerprint). |
| **Imprint** | Snapshot cifrado de estado autenticado (cookies, localStorage, IndexedDB) clonado entre Raptors. |
| **Flare** | Túnel HITL efêmero: pausa só o Raptor bloqueado (CAPTCHA/2FA/passkey/pagamento) e retoma. |

## Documentação Rowser

- [`docs/rowser/ARCHITECTURE.md`](docs/rowser/ARCHITECTURE.md) — arquitetura real, gap vs spec
  Gemini e fases 0–6 com critérios de aceite.
- [`docs/rowser/MCP.md`](docs/rowser/MCP.md) — as 35/36 tools atuais, superfícies e autoria Swarm.
- [`docs/rowser/SECURITY.md`](docs/rowser/SECURITY.md) — garantias de segredo, anti-egresso e gaps
  conhecidos.
- [`docs/rowser/TOOLS.md`](docs/rowser/TOOLS.md) — contrato das 9 tools-alvo
  (`spawn_raptor`, `hunt`, `navigate`, `ax_snapshot`, `act`, `vault_fill`, `request_flare`,
  `imprint_save`, `imprint_clone`) + `destroy_raptor`, `vault_totp`, `human_control`.
- [`docs/rowser/README.md`](docs/rowser/README.md) — índice curto de `docs/rowser/`.
- [`docs/rowser/BRAND.md`](docs/rowser/BRAND.md) — marca, paleta, tom e glossário.
- [`docs/rowser/PERCEPTION.md`](docs/rowser/PERCEPTION.md) — **Fase 3 consolidada**: AX/`act`/
  SoM, segurança, medições §12-3 (corpus/tokens, round-trip, poda, p95 5k, caps, aria
  byte-idêntico, OOPIF), gaps.
- [`docs/rowser/PERCEPTION-TOKENS.md`](docs/rowser/PERCEPTION-TOKENS.md) — corpus real de 12
  páginas + tokenizers (LA-P0-03 medido; LA-P1-03 disparado).
- [`docs/rowser/SOM.md`](docs/rowser/SOM.md) — Set-of-Mark sob demanda `screenshot{som:true}`
  (P3-08; B10 primeiro; nunca percepção primária).
- [`docs/rowser/VAULT-AUDIT.md`](docs/rowser/VAULT-AUDIT.md) — P5-09 registry escopado zeroize +
  P5-10 audit de campos fechados (wiring vivo `0c1df3b`; residuais G1/G2 documentados).
- [`docs/rowser/PF-P0-BASELINE.md`](docs/rowser/PF-P0-BASELINE.md) — baseline PF-P0-01/PF-P0-02
  (dhat bloqueado) + estado P6-01.
- [`docs/rowser/P6-ENGINE.md`](docs/rowser/P6-ENGINE.md) — **Fase 6 (Engine) consolidada
  (Wave 1 @ `b6398f3` + `p6-05b` @ `2716885`)**: P6-03 registrado por diretiva do operador
  (2026-12-15; não é aceite formal), P6-01 corpus de 216 sessões (40,1% bloqueado,
  atribuição a tells não provada), P6-02 CEF prebuilt medido e recomendado (não
  preterido, sem runtime), P6-04 scaffold `cxx` hello-world 5/5 sem build Chromium,
  P6-05 `trait Engine` + `CdpEngine` (17 testes) e `p6-05b` `ContentEngine` sobre host
  JSONL com paridade de contrato/rollback sobre double (26 testes, sem host real);
  **§12-6 não fechado**.
- [`docs/rowser/P6-01-CORPUS.md`](docs/rowser/P6-01-CORPUS.md) ·
  [`docs/rowser/ENGINE-EVAL.md`](docs/rowser/ENGINE-EVAL.md) — evidência primária de
  P6-01 (corpus/capacidade) e P6-02 (CEF vs `//content`).
- [`docs/rowser/PRODUCT-VISUAL.md`](docs/rowser/PRODUCT-VISUAL.md) — conceito visual e intenção
  de produto (Intent Launch → Parallel Swarm → Automated Packs; §8 desktop/web com C9–C15;
  wireframes em `docs/rowser/assets/product-visual-wireframe.svg` e
  `product-visual-desktop-wireframe.svg`; UI ainda não implementada).
- [`docs/rowser/RESEARCH-INTERVENTION-BRIDGE.md`](docs/rowser/RESEARCH-INTERVENTION-BRIDGE.md) ·
  [`docs/rowser/RESEARCH-BRIDGE-ARCHITECTURE.md`](docs/rowser/RESEARCH-BRIDGE-ARCHITECTURE.md) ·
  [`docs/rowser/RESEARCH-WORKFLOW-LEARNER-UX.md`](docs/rowser/RESEARCH-WORKFLOW-LEARNER-UX.md) —
  research da ponte de intervenção humana mínima/Human Relay e workflow Rust × automação ×
  UI/UX para leigos (tradução determinística de estado, fila anti-fadiga, alto impacto, handoff;
  C1–C8/C3/UX-01..07).
- [`docs/rowser/INTEGRATION.md`](docs/rowser/INTEGRATION.md) — integração atrás de flag:
  como habilitar, contratos das tools atrás da flag (`hunt`/`human_control` incluídas),
  arquitetura e pendências.
- Pesquisa consolidada: [`RUST-ENGINES.md`](docs/rowser/RUST-ENGINES.md) (engines/fase 6),
  [`RUST-STYLE-STREAMING.md`](docs/rowser/RUST-STYLE-STREAMING.md) (style/backpressure),
  [`RUST-PERF-LOWLEVEL.md`](docs/rowser/RUST-PERF-LOWLEVEL.md) (perf/low-level, IDs `PF-*`),
  [`RUST-LLM-AGENTS.md`](docs/rowser/RUST-LLM-AGENTS.md) (LLM/agents/MCP, IDs `LA-*`, spikes S1–S7),
  [`RESEARCH-SYNTHESIS.md`](docs/rowser/RESEARCH-SYNTHESIS.md) (síntese/ADRs, §1A pesquisas 5–6),
  [`RESEARCH-ACTIONS.md`](docs/rowser/RESEARCH-ACTIONS.md) (backlog RA-*/PF-*/LA-* com status aplicado;
  LA-P0-01/02/04/05 aplicados @ `eee9661`, LA-P0-03 medido @ `2a20502`, PF-P0-01 medido e
  PF-P0-02 bloqueado @ `4556f9c`, PF-P1/PF-P2 nada aplicado)
  e [`P6-01-HEADLESS-TELLS.md`](docs/rowser/P6-01-HEADLESS-TELLS.md) (baseline de tells de 1 host;
  corpus de 216 sessões medido na Fase 6 — [`P6-01-CORPUS.md`](docs/rowser/P6-01-CORPUS.md)).
- [`docs/rowser/CDP-LIMITS.md`](docs/rowser/CDP-LIMITS.md) — limites medidos do relay/extensão
  (`chrome.debugger`) e a decisão processo-por-Raptor (P1-11); 100 browser-contexts
  browser-level dentro do processo do Raptor medidos (`browser_context_lifecycle`, `ace2d10`).
- [`docs/rowser/EGRESS-MEASUREMENTS.md`](docs/rowser/EGRESS-MEASUREMENTS.md) — egresso/bypass/
  WebRTC/DNS medidos **via tool** (`egress_tool`, `4287ddc`); **407 autenticado via tool
  FECHADO** HTTP+CONNECT (`flank.proxyRef`+`Fetch`, `a373bc7`/`eee9661`; limites cert
  TLS/capability-mint/SOCKS) e egress público não medido. Gap-wave da Fase 1
  @ `4269f50` + close @ `9bef366`: soak 1 h medido (485524 hunts/3884192 tasks,
  RSS 5500→5108 kB slope -0,1 kB/s; 7 passed EXIT:0; workspace test8 EXIT 0
  1094/0/2), kill+supervisor em teste único (`hunt supervise`), RA-STREAM-05 parcial /
  RA-STREAM-07 aplicado (`StreamMetrics`); §12 Fase 1 atendido tecnicamente (ROADMAP).
- [`docs/rowser/ROADMAP.md`](docs/rowser/ROADMAP.md) — status real das fases 0–7 e próximos passos.
- [`docs/rowser/IMPRINT.md`](docs/rowser/IMPRINT.md) — Imprint cifrado: crate `rowser-imprint`,
  relay (CHIPS/isolated world/escopo/caps/clone), `PartialCapture` explícito de IndexedDB, soak
  100 clones e gate final da Fase 2 (@ `3e09994`).
- [`docs/rowser/IMPRINT-PROFILE-COPY.md`](docs/rowser/IMPRINT-PROFILE-COPY.md) — profile-copy
  (P2-10) como fallback para IndexedDB/Cache/service workers; decisão, limites e por que ainda
  **não** está wired no relay.
- [`docs/rowser/FLARE-AUDIT-TUNNEL.md`](docs/rowser/FLARE-AUDIT-TUNNEL.md) — P4-03/06/07 no crate
  `rowser-flare` (túnel RAII/registry, auditoria de campos fechados, concorrência/TTL) e p4-relay
  §8 (B10 stream, `request_flare`↔`HumanControl`, gate `protocol_send`, `PauseJournal`).
- [`docs/rowser/RESEARCH-REUSE.md`](docs/rowser/RESEARCH-REUSE.md) — adendo de
  reaproveitamento das 6 pesquisas nas próximas fases (Fase 1 residual/Fase 2/3+,
  gatilhos e “não fazer”); handoff primário da próxima sessão em
  `/var/tmp/fefo/ephemeral/rowser-20261215/PHASE-1-HANDOFF.md`.
- [`docs/rowser/HUMAN-CONTROL.md`](docs/rowser/HUMAN-CONTROL.md) — contrato de produto/UX do
  controle humano nativo (take over/release, estados, token, input, segurança) e status P0/P1
  do protótipo.
- [`docs/rowser/STREAM-RESEARCH.md`](docs/rowser/STREAM-RESEARCH.md) — pesquisa de transporte
  (MJPEG/WS × binário × WebRTC), medições locais, ADRs e plano de qualidade.
- [`brand/BRAND.md`](brand/BRAND.md) — contexto visual original (assets preservados).
- Pesquisa prévia e addenda do fork: [`docs/federation-v1.md`](docs/federation-v1.md),
  [`docs/federation-close.md`](docs/federation-close.md), [`NOTICE`](NOTICE).

## Open-core e licença

Engine/protocolo deste fork seguem **MIT** (upstream `anomalyco/browse`, ver [`LICENSE`](LICENSE) e
[`NOTICE`](NOTICE)); a direção open-core prevê engine/protocolos abertos e control plane cloud
proprietário em processo separado. Não há afiliação com OpenCode/anomalyco.
