# OTP (P5-07) — resolução antes do Flare

> Lane `p5-otp` (Fase 5). Base `6956257` (`rowser-integration`). Sem push/deploy.
> Biblioteca em `rust/crates/rowser-vault/src/otp/`; nenhuma tool/schema novo.
> PT-BR; ids EN; sem segredo/PII.

## Contrato

`rowser-vault` resolve um OTP de fontes configuradas (webhook HTTP e/ou IMAP)
**antes** de abrir um Flare:

- `OtpResolver::resolve()` tenta as fontes na ordem configurada dentro de um
  deadline total (default 30 s; máx 300 s). Um código que resolve é queimado num
  cache single-use em memória e devolvido como `OtpCode` (dentro de
  `SecretValue` zeroizing; sem `Display`/`Clone`; `Debug` redigido).
- `OtpResolver::resolve_before_flare(open_flare)` chama o hook de Flare
  **exatamente uma vez** só quando nenhum código resolveu, com `FlareReason`
  fechado (`no_code`/`timeout`/`unavailable`/`auth_refused`/`protocol`/
  `malformed`/`reused`/`misconfigured`). Sucesso OTP nunca chama o hook.
- `OtpCode::into_secret_value()` entrega o código opaco a um caminho de fill
  autorizado (ex. `ResolvedFillSecret::new` no relay).

## Erros fechados

`OtpError` (`InvalidConfig(&'static str)`, `Timeout`, `Unavailable`,
`AuthRefused`, `Protocol`, `NotFound`, `Malformed(&'static str)`, `Reused`).
Nenhuma variante carrega URL, credencial, corpo de mensagem ou código; `Display`
e `Debug` são seguros para log/audit. O cache guarda só digest truncado
SHA-256 (`otp-use-v1|` + código), nunca o código.

## Fontes

- **Webhook** (`WebhookClient`): GET (default) ou POST vazio, timeout por
  requisição, retry/backoff limitado (1–10 tentativas, cap 5 s; retenta só 5xx/429
  e indisponibilidade de transporte; timeout/401/403 retornam na hora), auth
  bearer ou basic via `SecretValue` (header `Authorization` zeroizado após o
  uso; `max_redirects(0)`), corpo limitado a 256 KiB e zeroizado. Extração
  estrita: campos JSON configuráveis (`code`/`otp` por default, 1–8 nomes) com
  exatamente um candidato de 6–8 dígitos; varredura do corpo só com
  `CodePolicy::with_body_scan`; ambiguidade → `Malformed`, nunca adivinha.
- **IMAP** (`ImapClient`): conversa mínima `greeting → LOGIN → SELECT →
  UID SEARCH UNSEEN → UID FETCH BODY.PEEK[TEXT]` das mensagens mais novas
  (cap 1–20), timeout único da troca, linhas ≤8 KiB e literal ≤64 KiB, extração
  6–8 dígitos estrita. A senha vai só no wire (`LOGIN`), em linha zeroizada após
  o write; erros/`Debug` nunca a mostram. `401/403`-equivalente IMAP
  (`NO`/`BAD` no LOGIN) → `AuthRefused`.

## Credencial

Credencial nunca é string inline logada: `OtpCredential::VaultRef(vault://…)`
resolvida em tempo de uso por `OtpSecretProvider` (trait injetada; o resolver do
relay é a implementação real) ou `OtpCredential::Value(SecretValue)`. `Debug` de
config/cliente/credencial é redigido.

## Ponto de wiring no relay (não feito)

`browse-relay/src/rowse.rs` registra a tool `request_flare` (~`:2747`) e abre o
Flare sem etapa OTP. O wiring correto é chamar
`OtpResolver::resolve_before_flare` antes de abrir o Flare e só abrir quando
`OtpResolution::NeedsFlare`; `rowse.rs` é owned de outra lane e **não** foi
editado. A consolidação da Fase 5 (p5-residual/OpenBao) também não o ligou: o
estado segue API + documentação. Nenhuma superfície de tool mudou (OFF 35/36,
ON 46/47 intactas por construção).

## Limites honestos

- **Mailbox real = gate humano `handoff` (parked):** nenhum servidor IMAP real
  ou credencial real foi usado; testes só com transporte fake/loopback.
- `TcpImapTransport` é TCP **plaintext**: IMAP implícito TLS (993) precisa de um
  adapter TLS injetado via `ImapTransport` (não entregue; `rustls` não é dep
  direta desta crate).
- Cache single-use é **memória apenas** (`OTP_CACHE_DURABILITY`): restart perde
  os códigos queimados.
- Webhook aceita só campos JSON string (número JSON perde zeros à esquerda e é
  recusado) e não valida assinatura do provedor OTP.
- IMAP extrai o código do corpo da mensagem mais nova com 6–8 dígitos
  inequívocos; mensagem ambígua é recusada e a próxima é tentada.
- OTP resolvido não preenche nada sozinho: quem preenche é o caminho de fill do
  relay (`vault_fill`/`fill_secret`), fora desta lane.
