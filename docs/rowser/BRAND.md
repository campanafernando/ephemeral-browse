# Rowser — Marca (BRAND)

> Org: **ephemeral.co** · Produto: **rowser** (em prosa: Rowser) · Docs: <https://rowser.ephemeral.co>
> Material visual original preservado em [`brand/`](../../brand/) — **não redesenhar, não alterar
> proporções/cores**. Este arquivo descreve o sistema para uso consistente em README, CLI e docs.

## Assets

| Arquivo | Uso |
|---|---|
| `brand/logo-raptor.jpg` | Símbolo isolado (cabeça de velociraptor geométrica low-poly). |
| `brand/brand-identity-primary.jpg` | Folha de identidade: lockup horizontal claro/dark, ícone desktop, favicon 32/16, paleta. |
| `brand/brand-identity-swarm.jpg` | Lockup de matilha (3 cabeças) para Pack/Hunt. |
| `brand/BRAND.md` | Contexto visual e regras de uso originais. |

## Paleta

| Token | Hex | Uso |
|---|---|---|
| Core Brand (deep slate) | `#0F172A` | Fundo dark, superfícies principais, texto em fundo claro. |
| Burnt Rust (accent) | `#D9531E` | Ação/destaque, pescoço do raptor, links de decisão. |
| Secondary Accent (tactical slate) | `#475569` | Superfícies secundárias, texto de apoio. |
| Structural Neutral (cool steel) | `#94A3B8` | Texto mudo, bordas, estados inativos. |

Flat, sem gradientes decorativos, sem mascotes extras. Fundo claro = versão primária; fundo
`#0F172A` = versão dark.

## Wordmark e tom

- Wordmark sempre minúsculo: `rowser`. Em prosa/título: `Rowser`.
- Tagline de referência: **“Enterprise browser — built in Rust”**.
- Tom: zero-bloat CLI/TUI; imperativo, curto, sem adjetivos. `rowser <verbo> <substantivo> --flag`;
  cada linha de help tem uma frase.
- Símbolo único = `logo-raptor`; marca de pack/matilha = `brand-identity-swarm`.
- Não usar marcas/ logos de Chrome, Google, OpenCode ou anomalyco.

## Glossário Swarm (nomes exatos em código/tipos/CLI/protocolos)

| Termo | Definição em uma linha |
|---|---|
| **Pack** | Control plane Rust (tokio) — filas, concorrência, ciclo de vida, MCP/gRPC/UDS. |
| **Raptor** / `RaptorSession` | Sessão/aba efêmera isolada (contexto de armazenamento próprio). |
| **Hunt** | Onda paralela sincronizada de N Raptors, barreira + telemetria. |
| **Flank** / `FlankProxy` | Isolamento de rede/identidade por Raptor (proxy, timezone, locale, viewport, anti-leak). |
| **Imprint** | Snapshot cifrado copy-on-write de estado autenticado, clonado entre Raptors. |
| **Flare** | Túnel HITL efêmero; pausa só o Raptor bloqueado e destrói a sessão ao resolver. |

## Conceito visual de produto (UI) — 2026-12-15

O operador forneceu um conceito visual de 3 telas mobile (**Intent Launch**, **Parallel Swarm**,
**Automated Packs**) adotado como norte de UX/intenção de produto: console de operações de swarm
(intenção → Hunt → Packs), superfície clara com a paleta oficial e accent `#D9531E` só em
ação/progresso/aba ativa. Contrato estruturado, tokens, wireframe e mapa honesto para as primitivas
reais: [`PRODUCT-VISUAL.md`](PRODUCT-VISUAL.md) e
[`assets/product-visual-wireframe.svg`](assets/product-visual-wireframe.svg). Não altera os assets
originais em `brand/` nem redesenha o símbolo; UI mobile/console ainda não implementada.

## Domínios e repositórios

- `ephemeral.co` — org, docs index, brand.
- `rowser.ephemeral.co` — docs públicos do produto.
- `cloud.ephemeral.co` — control plane privado (auth).
- Repos: `rowser` (engine/control plane/docs), `rowser-mcp` (fork renomeado deste repo),
  `ephemeral` (brand/docs). Extensão mantém id/`key`; nome legado `browse` permanece na Fase 0.
