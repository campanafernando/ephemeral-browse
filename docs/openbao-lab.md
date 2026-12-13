# OpenBao lab — pinned 2.7.3 evidence + corrections

> Fork addendum (ephemeral-browse): describes lab evidence for a private
> secret-store deployment behind the generic `vault://` resolver in
> `docs/federation-v1.md`. MIT License (see `LICENSE`). **No OpenBao client
> ships in this public fork**; this note records server semantics verified
> against a real binary so a private deployment does not re-learn them.

## Lab shape (evidence, redacted)

- Pinned official binary OpenBao **v2.7.3** (linux/amd64 tarball, sha256
  verified against the published `checksums.txt`; GPG/sigstore verify is a
  deploy-window step — the lab host had no `gpg`).
- Dev server on loopback only (`127.0.0.1:18200`), root token in a
  mode-0600 file (names only in evidence, never values), declarative file
  audit, KV v2 with least-privilege policies (`browser-ro` reads
  `kv/data/browser/*` only; `pii-ro` reads `kv/data/pii/*` only).
- Suites: `run-lab.sh` (download/verify/start/stop), `test-openbao.sh`
  (gate suite), `snapshot-drill.sh` (config-mode Raft drill). The scripts,
  binary and evidence logs are **lab artifacts kept outside this repo** —
  they are not shipped here; this note is the durable record of what they
  proved. Results: **114/114** gate checks + **28/28** snapshot-drill checks.
- Proven: KV v2 versioning + destroy-old-version rotation; AppRole
  least-privilege/cross-read 403 matrix (own prefix 200; sibling prefix,
  write, metadata read, list all 403; wrong/revoked token refused);
  response wrapping single-use + TTL expiry + exact `creation_path` lookup
  validated **before** unwrap; audit log present with HMAC-hashed fields
  and **zero plaintext canaries/tokens**; sealed/stopped-server failure
  modes; snapshot save → restore on same node and on a fresh node.
- Dev mode is **in-memory** (restart loses data, auto-unseals) — loopback
  lab semantics only, never production Raft semantics. Not tested:
  Shamir 5/3 ceremony/rekey drill (drill used 1/1), TLS listener variant,
  cross-version restore/upgrade rollback, audit shipping/SIGHUP rotation.

## 2.7.3 corrections (supersede earlier design notes)

1. **Audit is declarative-only.** API audit-device creation is refused on
   2.7.3 (`400 "cannot enable audit device via API; use declarative,
   config-based audit device management instead"`, CVE-2025-54997 fix).
   Put `audit "file" "file" { options { file_path = … } }` in `config.hcl`;
   `bao audit enable` fails.
2. **Snapshotter needs `read`, not just `update`.** `["update"]` (and
   `update,sudo` / `sudo` alone) gets 403 on `sys/storage/raft/snapshot`;
   `read, update` saves snapshots (200). Grant `read` (+`update` tested).
3. **Wrapping uses a header, not a query param.** `?wrap_ttl=` does **not**
   wrap on reads/secret-id generation (a first lab run leaked plaintext
   into the response — caught by tests). Use `X-Vault-Wrap-TTL: 60s`.
   Caught wrapping tokens can be looked up credential-less
   (`POST sys/wrapping/lookup` with token in body → exact `creation_path`),
   then unwrapped exactly once.
4. **`secret_id_accessor` is the field name.** Destroy takes
   `{"secret_id_accessor": …}` (`{"accessor": …}` → 400). The secret-id
   accessor **LIST endpoint is absent (404) on 2.7.3** — capture
   `data.secret_id_accessor` from the generation response. (Token revoke
   still uses `accessor` — different field, easy to confuse.)
5. **Snapshot restore on a fresh node:** restore-before-init → sealed 503;
   init with new keys + plain restore → hash-mismatch 400. Proven sequence:
   `bao operator raft snapshot restore -force <snap>`, then unseal with the
   **original source share** (not the fresh node's key) → reads succeed,
   original tokens valid again, audit device listed, one leader voter.

Also observed: `-dev-root-token-id` is the correct flag (no
`-dev-root-token` in 2.7.3; custom non-UUID ids rejected), and
`disable_mlock = true` logs “unknown or unsupported field” on the 2.7.3
Linux binary — verify the field name/effect on the production image before
deploy. Snapshot files are full-state secrets: mode 0600, encrypted at rest
in any real deployment.

## Rust `fill_secret` integration against this lab

`browse-page/tests/openbao_it.rs` (test-only, no product OpenBao client) runs a
real KV v2 read through a test `SecretResolver` and a real headless Chrome
fill: **6/6** (happy fill, wrong origin/pair, unallowed frame before resolve,
resolver 403, timeout). Run with the lab and Chrome:

```sh
OPENBAO_TOKEN_FILE=<lab>/root-token.txt \
BROWSE_TEST_CHROME=/path/to/chrome \
cargo test -p browse-page --test openbao_it -- --test-threads=1
```

It skips when the token file/lab is absent, so the public suite stays
offline-safe.

## What this does not prove

Production topology (single-node Raft on a private network, no public
domain, unseal/backup/restore operations, TLS) is a separate private
deployment concern with its own acceptance gates (restore drill with real
shares, seal monitor, rotation drills). The lab proves protocol semantics
and the five corrections above; it is not a production readiness claim.
