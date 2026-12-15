# Rowser — Roadmap (status real)

> Estado em 2026-12-15, branch de integração `rowser-integration` (docs na base
> `efddb6c`). Fonte de verdade da integração atrás de flag:
> [`INTEGRATION.md`](INTEGRATION.md). Critérios de aceite originais das fases em
> [`ARCHITECTURE.md`](ARCHITECTURE.md) §4; contrato das tools em
> [`TOOLS.md`](TOOLS.md). Identificadores/comandos em inglês; texto em PT-BR.

## Status por fase

| Fase | Entrega | Status real | Evidência |
|---|---|---|---|
| 0 | CLI/pacote `rowser`, alias, marca/docs, updater isolado, contrato das 9 tools | **Feita** | Superfície default intacta: 35 tools MCP com Labs off / 36 registradas |
| 1 | Raptor isolado + Flank | **Protótipo provado + integração parcial** | Protótipo: `Target.createBrowserContext` isolou cookies/storage e resolveu 407 via `Fetch` em teste (Chrome 159). Integrado: **processo Chromium por Raptor** (`launch_raptor`), sem pool multi-contexto; proxy auth/SOCKS do driver pendentes |
| 2 | Imprint cifrado + clone | **Protótipo provado + integração parcial** | Envelope ChaCha20-Poly1305/AAD/sha256 com canário ausente provado; integrado **em memória** (cookies + local/sessionStorage), **sem IndexedDB**, sem persistência em disco |
| 3 | Percepção AX | **Protótipo provado + integrada** | Fixture: 290 nós → 30 (−90% vs HTML cru na projeção). Integrado: `ax_snapshot` `compact`/`aria`/`ax` **sem emitir `value`**; OOPIF fora da sessão principal |
| 4 | Flare HITL por Raptor | **Protótipo provado + integração parcial** | Crate `rowser-flare`: token single-use + teste 3 Raptors (irmãos seguem). Integrado: `request_flare` via `handoff` atual + token interno; ator/WebRTC/QUIC **não wired** |
| 5 | Vault + TOTP | **Protótipo provado + integração parcial** | `rowser-vault`: vetores RFC 6238 validados, `SecretValue` zeroizado. Integrado como lib/helper; `vault_fill` delega a `fill_secret`, **fill TOTP não wired** |
| 6 | Engine `//content` | **Não iniciada** | Gatilhos de [`ARCHITECTURE.md`](ARCHITECTURE.md) inalterados (exigência de produção impossível via CDP + impacto medido + equipe C++ aprovada) |

## O que a integração entrega hoje (atrás de flag, default OFF)

- Flag `OPENCODE_BROWSER_ROWSER_TOOLS=1` / `ROWSER_TOOLS=1` registra 7 tools:
  `spawn_raptor`, `destroy_raptor`, `ax_snapshot`, `imprint_save`,
  `imprint_clone`, `request_flare`, `vault_fill`. `navigate` existente opera na
  aba Raptor. `hunt` e `act` **não** registrados.
- Gates relatados: `browse-cdp/tests/raptor.rs` 6 passed (Chrome real, nível
  driver); `browse-relay/tests/rowse_tools.rs` 12 passed (fakes, sem Chrome);
  libs `browse-relay`/`rowse`/`browser-cdp` verdes; clippy limpo nos crates
  tocados. Comandos completos em [`INTEGRATION.md`](INTEGRATION.md) §7.
- **E2E por cadeia via relay+MCP ainda não executada** (`spawn_raptor →
  navigate → ax_snapshot → imprint_save → imprint_clone → destroy_raptor` com
  Chrome real): hoje há prova do driver e prova das tools, não a cadeia.

## Próximos passos / pendências (ordem sugerida, sem promessa de data)

1. **E2E da cadeia** com relay real + flag + Chrome (fecha a prova que falta).
2. **P0 `execute`** (registry de segredo) antes de ampliar exposição — ver
   [`SECURITY.md`](SECURITY.md).
3. **Proxy/Flank hardening:** auth 407 via `Fetch` no driver, `proxyRef` do
   vault, bypass/SOCKS testados, emulação também em sessões OOPIF.
4. **Imprint:** persistência cifrada fora da memória, IndexedDB, multi-origem.
5. **Flare:** decidir ator `PausedForHuman` × `handoff` atual; transporte
   (stream/WebRTC/QUIC) só com caso real.
6. **Vault:** wired de fill TOTP (schema/resolver) sobre o helper existente.
7. **Escala:** pool/`createBrowserContext`, `hunt` com barreira/telemetria,
   `act` composto — só após 1–3, com medição.

Relay vivo, `opencode.json`, OpenBao e painel permanecem intocados até janela
gated própria (ver [`ARCHITECTURE.md`](ARCHITECTURE.md) §6).
