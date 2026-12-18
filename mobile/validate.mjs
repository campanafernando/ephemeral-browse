#!/usr/bin/env node
// e3-mobile-prep validator — pure Node stdlib, read-only, no network/installs.
// Validates the placeholder-only TWA/PWA mobile scaffold and reports official raster
// availability vs the OP-3 (unsigned) icon budget.
import { existsSync, readFileSync, readdirSync, statSync } from "node:fs"
import path from "node:path"
import { fileURLToPath } from "node:url"

const HERE = path.dirname(fileURLToPath(import.meta.url))
const ROOT = path.resolve(HERE, "..")
const rel = (p) => path.relative(ROOT, p) || "."

const HELP = `Usage: node mobile/validate.mjs [--help]

Validates the Rowser mobile V1 prep scaffold (templates only; no APK build):
  - templates parse as JSON
  - placeholder-only host/package/fingerprint; no real domains, keys, tokens or PII
  - PWA manifest start_url/scope/id under /ui/; official icon names and dimensions
  - TWA manifest startUrl under /ui/; no signing keys/fingerprints/data-bearing fields
  - assetlinks structure (handle_all_urls, android_app, placeholder package/fingerprint)
  - assetlinks/.well-known not wired into relay sources (read-only scan)
  - official rasters exist in docs/rowser/assets/v1 with matching PNG dimensions (read-only)
  - reports sizes vs OP-3 icon budget parsed from scripts/ui-budget.ts (never copies assets)

Exit 0: templates valid (icon-budget overage is reported as a gated blocker, not a
template violation). Exit 1: one or more violations.

No writes, no network, no browser, no toolchain installs.`

const ALLOWED_PLACEHOLDERS = new Set([
  "<C13_OPERATOR_HOST>",
  "<PACKAGE_ID>",
  "<RELEASE_SIGNING_SHA256_FINGERPRINT>",
])

const OFFICIAL_ICONS = [
  { file: "swarm-icon-192.png", src: "/ui/assets/swarm-icon-192.png", width: 192, height: 192, sizes: "192x192", purpose: "any" },
  { file: "swarm-icon-512.png", src: "/ui/assets/swarm-icon-512.png", width: 512, height: 512, sizes: "512x512", purpose: "any" },
  { file: "swarm-maskable-512.png", src: "/ui/assets/swarm-maskable-512.png", width: 512, height: 512, sizes: "512x512", purpose: "maskable" },
  { file: "swarm-icon-180.png", src: "/ui/assets/swarm-icon-180.png", width: 180, height: 180, sizes: "180x180", purpose: "apple-touch-icon" },
]
const OFFICIAL_BY_FILE = new Map(OFFICIAL_ICONS.map((icon) => [icon.file, icon]))
const OFFICIAL_BY_SRC = new Map(OFFICIAL_ICONS.map((icon) => [icon.src, icon]))

const PWA_TEMPLATE = path.join(ROOT, "mobile/pwa/manifest.webmanifest.template.json")
const TWA_TEMPLATE = path.join(ROOT, "mobile/twa/twa-manifest.template.json")
const ASSETLINKS_TEMPLATE = path.join(ROOT, "mobile/twa/assetlinks.template.json")
const README = path.join(ROOT, "mobile/README.md")
const DOC = path.join(ROOT, "docs/rowser/MOBILE-PREP.md")

const entries = []
let violations = 0
const ok = (message) => entries.push({ status: "ok", message })
const fail = (message) => {
  violations += 1
  entries.push({ status: "FAIL", message })
}
const gate = (message) => entries.push({ status: "gate", message })
const info = (message) => entries.push({ status: "info", message })

const isRecord = (value) => typeof value === "object" && value !== null && !Array.isArray(value)
const isPlaceholder = (value) => typeof value === "string" && /^<[A-Z0-9_]+>$/.test(value)
const underUi = (value) =>
  typeof value === "string" && value.startsWith("/ui/") && !value.includes("..") && !value.includes("//") && !/[?#]/.test(value)

function readJson(file, label) {
  if (!existsSync(file)) {
    fail(`${label}: missing ${rel(file)}`)
    return null
  }
  try {
    return JSON.parse(readFileSync(file, "utf8"))
  } catch (error) {
    fail(`${label}: invalid JSON in ${rel(file)}: ${error.message}`)
    return null
  }
}

// ---- raw template scans ----------------------------------------------------------
const SECRET_PATTERNS = [
  ["private key block", /-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----/],
  ["Google API key", /\bAIza[0-9A-Za-z_-]{35}\b/],
  ["GitHub token", /\bgh[pousr]_[A-Za-z0-9_]{20,}\b/],
  ["sk- style token", /\bsk-[A-Za-z0-9_-]{20,}\b/],
  ["Slack token", /\bxox[baprs]-[0-9A-Za-z-]{10,}\b/],
  ["JWT-like value", /\beyJ[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+\b/],
  ["Bearer value", /\bBearer\s+[A-Za-z0-9._~+/=-]{8,}/i],
  ["email", /[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}/],
  ["CPF-like value", /\b\d{3}\.\d{3}\.\d{3}-\d{2}\b/],
  ["real certificate fingerprint", /(?:[0-9A-Fa-f]{2}:){15,}[0-9A-Fa-f]{2}|\b[0-9A-Fa-f]{64}\b/],
  ["loopback/live relay literal", /(?:\blocalhost\b|127\.0\.0\.1|0\.0\.0\.0|:19988)/i],
  ["cleartext http URL", /http:\/\//i],
  ["real domain-like value", /\b[a-z0-9-]+\.(?:com|net|org|io|dev|app|br|local)\b/i],
  ["IPv4 literal", /\b\d{1,3}(?:\.\d{1,3}){3}\b/],
]

function scanTemplateRaw(file, label) {
  const raw = readFileSync(file, "utf8")
  let hits = 0
  for (const [name, re] of SECRET_PATTERNS) {
    const match = raw.match(re)
    if (match) {
      fail(`${label}: forbidden ${name} in ${rel(file)}: ${JSON.stringify(match[0].slice(0, 40))}`)
      hits += 1
    }
  }
  for (const match of raw.matchAll(/https?:\/\/[^\s"']+/g)) {
    const full = match[0]
    if (!full.startsWith("https://<C13_OPERATOR_HOST>/")) {
      fail(`${label}: URL must be https://<C13_OPERATOR_HOST>/... placeholder-only, got ${JSON.stringify(full.slice(0, 60))}`)
      hits += 1
    }
  }
  if (hits === 0) ok(`${label}: no secret/PII/real-domain/loopback patterns`)
}

// ---- recursive key/value scans ---------------------------------------------------
const BANNED_KEY_PARTS = [
  "token",
  "secret",
  "password",
  "passwd",
  "credential",
  "cookie",
  "storage",
  "session",
  "fetch",
  "websocket",
  "apikey",
  "privatekey",
  "signingkey",
  "keystore",
  "database",
  "indexeddb",
  "serviceworker",
  "service_worker",
  "bearer",
  "authorization",
  "email",
  "phone",
  "cpf",
  "address",
  "endpoint",
  "relay",
  "vault",
  "handoff",
  "content",
  "data",
]

function scanJson(value, at, label, problems) {
  if (typeof value === "string") {
    for (const match of value.matchAll(/<[^>]*>/g)) {
      if (!ALLOWED_PLACEHOLDERS.has(match[0])) problems.push(`${label}: ${at} contains non-placeholder token ${JSON.stringify(match[0])}`)
    }
    return
  }
  if (Array.isArray(value)) {
    value.forEach((item, index) => scanJson(item, `${at}[${index}]`, label, problems))
    return
  }
  if (isRecord(value)) {
    for (const [key, nested] of Object.entries(value)) {
      const normalized = key.toLowerCase().replace(/[^a-z0-9]/g, "")
      for (const part of BANNED_KEY_PARTS) {
        if (normalized.includes(part)) problems.push(`${label}: banned/data-bearing key ${at}.${key}`)
      }
      scanJson(nested, `${at}.${key}`, label, problems)
    }
  }
}

function checkPlaceholderOnly(value, at, label, problems, expected) {
  if (value !== expected) {
    problems.push(`${label}: ${at} must be exactly placeholder ${expected}, got ${JSON.stringify(value)}`)
    return false
  }
  return true
}

// ---- PWA manifest ----------------------------------------------------------------
function validatePwa(manifest) {
  const label = "pwa manifest"
  if (!isRecord(manifest)) {
    fail(`${label}: top-level must be a JSON object`)
    return
  }
  const problems = []
  scanJson(manifest, "$", label, problems)
  if (manifest.start_url !== "/ui/" || !underUi(manifest.start_url)) {
    problems.push(`${label}: start_url must be /ui/, got ${JSON.stringify(manifest.start_url)}`)
  }
  if (manifest.scope !== "/ui/" || !underUi(manifest.scope)) {
    problems.push(`${label}: scope must be /ui/, got ${JSON.stringify(manifest.scope)}`)
  }
  if (manifest.id !== undefined && (!underUi(manifest.id) || manifest.id !== "/ui/")) {
    problems.push(`${label}: id must be /ui/ when present, got ${JSON.stringify(manifest.id)}`)
  }
  if (manifest.display !== "standalone") problems.push(`${label}: display must be standalone`)
  for (const field of ["background_color", "theme_color"]) {
    if (typeof manifest[field] !== "string" || !/^#[0-9A-Fa-f]{6}$/.test(manifest[field])) {
      problems.push(`${label}: ${field} must be a #RRGGBB color`)
    }
  }
  if (!Array.isArray(manifest.icons)) {
    problems.push(`${label}: icons must be an array`)
  } else {
    const seen = new Set()
    for (const [index, icon] of manifest.icons.entries()) {
      const at = `icons[${index}]`
      if (!isRecord(icon)) {
        problems.push(`${label}: ${at} must be an object`)
        continue
      }
      const src = icon.src
      if (typeof src !== "string" || !src.startsWith("/ui/assets/")) {
        problems.push(`${label}: ${at}.src must be under /ui/assets/, got ${JSON.stringify(src)}`)
        continue
      }
      const base = path.posix.basename(src)
      const official = OFFICIAL_BY_SRC.get(src)
      if (!official || base !== icon.src.split("/").pop()) {
        problems.push(`${label}: ${at}.src ${JSON.stringify(src)} is not an official asset path`)
        continue
      }
      if (seen.has(official.file)) problems.push(`${label}: ${at} duplicates ${official.file}`)
      seen.add(official.file)
      if (icon.sizes !== official.sizes) {
        problems.push(`${label}: ${at}.sizes must be ${official.sizes} for ${official.file}, got ${JSON.stringify(icon.sizes)}`)
      }
      if (icon.type !== "image/png") problems.push(`${label}: ${at}.type must be image/png`)
      if (icon.purpose !== official.purpose) {
        problems.push(`${label}: ${at}.purpose must be ${official.purpose} for ${official.file}, got ${JSON.stringify(icon.purpose)}`)
      }
    }
    for (const official of OFFICIAL_ICONS) {
      if (!seen.has(official.file)) problems.push(`${label}: missing official icon ${official.file}`)
    }
  }
  for (const problem of problems) fail(problem)
  if (problems.length === 0) {
    ok(`${label}: start_url/scope/id /ui/; ${manifest.icons.length} official icons with declared dimensions`)
  }
}

// ---- TWA manifest -----------------------------------------------------------------
function validateTwa(twa) {
  const label = "twa manifest"
  if (!isRecord(twa)) {
    fail(`${label}: top-level must be a JSON object`)
    return
  }
  const problems = []
  scanJson(twa, "$", label, problems)
  for (const key of ["signingKey", "signing_key", "keyStore", "keystore", "fingerprints", "additionalTrustedOrigins", "retainedBundles"]) {
    if (key in twa) problems.push(`${label}: key ${key} is forbidden in the template`)
  }
  checkPlaceholderOnly(twa.packageId, "packageId", label, problems, "<PACKAGE_ID>")
  checkPlaceholderOnly(twa.host, "host", label, problems, "<C13_OPERATOR_HOST>")
  if (!underUi(twa.startUrl)) problems.push(`${label}: startUrl must be under /ui/, got ${JSON.stringify(twa.startUrl)}`)
  if (twa.webManifestUrl !== "https://<C13_OPERATOR_HOST>/ui/manifest.webmanifest") {
    problems.push(`${label}: webManifestUrl must be https://<C13_OPERATOR_HOST>/ui/manifest.webmanifest`)
  }
  if (twa.iconUrl !== "https://<C13_OPERATOR_HOST>/ui/assets/swarm-icon-512.png") {
    problems.push(`${label}: iconUrl must point at official /ui/assets/swarm-icon-512.png via placeholder host`)
  }
  if (twa.maskableIconUrl !== "https://<C13_OPERATOR_HOST>/ui/assets/swarm-maskable-512.png") {
    problems.push(`${label}: maskableIconUrl must point at official /ui/assets/swarm-maskable-512.png via placeholder host`)
  }
  if (twa.display !== "standalone") problems.push(`${label}: display must be standalone`)
  if (typeof twa.name !== "string" || twa.name.trim() === "") problems.push(`${label}: name is required`)
  if (typeof twa.launcherName !== "string" || twa.launcherName.trim() === "") problems.push(`${label}: launcherName is required`)
  if (typeof twa.appVersionName !== "string" || !/^\d+\.\d+\.\d+$/.test(twa.appVersionName)) {
    problems.push(`${label}: appVersionName must be semver-like (pilot 0.0.1)`)
  }
  if (!Number.isInteger(twa.appVersionCode) || twa.appVersionCode < 1) problems.push(`${label}: appVersionCode must be a positive integer`)
  if (twa.enableNotifications !== false) problems.push(`${label}: enableNotifications must be false`)
  if (!Array.isArray(twa.shortcuts) || twa.shortcuts.length !== 0) problems.push(`${label}: shortcuts must be an empty array`)
  if (!isRecord(twa.features) || Object.keys(twa.features).length !== 0) problems.push(`${label}: features must be an empty object`)
  for (const problem of problems) fail(problem)
  if (problems.length === 0) {
    ok(`${label}: placeholders only; startUrl /ui/; no signing keys/fingerprints/data-bearing fields`)
  }
}

// ---- assetlinks -------------------------------------------------------------------
function validateAssetlinks(statements) {
  const label = "assetlinks"
  if (!Array.isArray(statements) || statements.length === 0) {
    fail(`${label}: top-level must be a non-empty JSON array`)
    return
  }
  const problems = []
  scanJson(statements, "$", label, problems)
  for (const [index, statement] of statements.entries()) {
    const at = `[${index}]`
    if (!isRecord(statement)) {
      problems.push(`${label}: ${at} must be an object`)
      continue
    }
    const keys = Object.keys(statement)
    for (const key of keys) if (!["relation", "target"].includes(key)) problems.push(`${label}: ${at} unexpected key ${key}`)
    if (!Array.isArray(statement.relation) || !statement.relation.includes("delegate_permission/common.handle_all_urls")) {
      problems.push(`${label}: ${at}.relation must include delegate_permission/common.handle_all_urls`)
    }
    const target = statement.target
    if (!isRecord(target)) {
      problems.push(`${label}: ${at}.target must be an object`)
      continue
    }
    for (const key of Object.keys(target)) {
      if (!["namespace", "package_name", "sha256_cert_fingerprints"].includes(key)) {
        problems.push(`${label}: ${at}.target unexpected key ${key}`)
      }
    }
    if (target.namespace !== "android_app") problems.push(`${label}: ${at}.target.namespace must be android_app`)
    checkPlaceholderOnly(target.package_name, `${at}.target.package_name`, label, problems, "<PACKAGE_ID>")
    if (!Array.isArray(target.sha256_cert_fingerprints) || target.sha256_cert_fingerprints.length === 0) {
      problems.push(`${label}: ${at}.target.sha256_cert_fingerprints must be a non-empty placeholder array`)
    } else {
      for (const [fpIndex, fingerprint] of target.sha256_cert_fingerprints.entries()) {
        checkPlaceholderOnly(
          fingerprint,
          `${at}.target.sha256_cert_fingerprints[${fpIndex}]`,
          label,
          problems,
          "<RELEASE_SIGNING_SHA256_FINGERPRINT>",
        )
      }
    }
  }
  for (const problem of problems) fail(problem)
  if (problems.length === 0) {
    ok(`${label}: array of ${statements.length} handle_all_urls statement(s); android_app placeholder package + fingerprint`)
  }
}

// ---- relay wiring guard (read-only) ----------------------------------------------
function walkFiles(dir, out = []) {
  if (!existsSync(dir)) return out
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name)
    if (entry.isDirectory()) walkFiles(full, out)
    else if (entry.isFile()) out.push(full)
  }
  return out
}

function checkRelayWiring() {
  const sources = path.join(ROOT, "rust/crates/browse-relay/src")
  const buildRs = path.join(ROOT, "rust/crates/browse-relay/build.rs")
  if (!existsSync(sources) || !existsSync(buildRs)) {
    fail(`wiring: relay source paths missing under ${rel(sources)}`)
    return
  }
  const files = [...walkFiles(sources), buildRs]
  const hits = []
  for (const file of files) {
    const lines = readFileSync(file, "utf8").split(/\r?\n/)
    lines.forEach((line, index) => {
      if (/assetlinks|\.well-known/i.test(line)) hits.push(`${rel(file)}:${index + 1}`)
    })
  }
  if (hits.length > 0) {
    fail(`wiring: assetlinks/.well-known referenced in relay sources: ${hits.join(", ")}`)
  } else {
    ok(`wiring: no assetlinks/.well-known route in relay sources (${files.length} files scanned)`)
  }
  const wiredUi = ["ui/manifest.webmanifest", "rust/crates/browse-relay/ui-dist/manifest.webmanifest"]
    .filter((file) => existsSync(path.join(ROOT, file)))
  if (wiredUi.length > 0) info(`wiring: PWA manifest present in UI tree (${wiredUi.join(", ")}); template lane did not copy it`)
  else ok("wiring: no PWA manifest wired into ui/ or ui-dist in this tree")
}

// ---- official rasters + OP-3 budget (read-only) -----------------------------------
function pngSize(buffer) {
  const signature = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]
  if (buffer.length < 24 || signature.some((byte, index) => buffer[index] !== byte)) return null
  if (buffer.toString("ascii", 12, 16) !== "IHDR") return null
  return { width: buffer.readUInt32BE(16), height: buffer.readUInt32BE(20) }
}

function parseBudget(source, key) {
  const match = source.match(new RegExp(`\\b${key}:\\s*([0-9]+(?:\\s*\\*\\s*[0-9]+)*)`))
  if (!match) return null
  return match[1].split("*").reduce((product, part) => product * Number(part.trim()), 1)
}

function checkOfficialAssets() {
  const assetsDir = path.join(ROOT, "docs/rowser/assets/v1")
  const budgetFile = path.join(ROOT, "scripts/ui-budget.ts")
  let iconBudget = 16 * 1024
  let indexBudget = 8 * 1024
  let totalBudget = 256 * 1024
  if (existsSync(budgetFile)) {
    const budgetSource = readFileSync(budgetFile, "utf8")
    const parsedIcons = parseBudget(budgetSource, "icons")
    const parsedIndex = parseBudget(budgetSource, "index")
    const parsedTotal = parseBudget(budgetSource, "total")
    if (parsedIcons === null || parsedIndex === null || parsedTotal === null) {
      fail(`assets: could not parse OP-3 budget constants from ${rel(budgetFile)}`)
    } else {
      iconBudget = parsedIcons
      indexBudget = parsedIndex
      totalBudget = parsedTotal
    }
  } else {
    fail(`assets: missing ${rel(budgetFile)} for OP-3 budget reference`)
  }

  const measured = []
  let problems = 0
  for (const official of OFFICIAL_ICONS) {
    const file = path.join(assetsDir, official.file)
    if (!existsSync(file)) {
      fail(`assets: missing official raster ${rel(file)}`)
      problems += 1
      continue
    }
    const buffer = readFileSync(file)
    const dims = pngSize(buffer)
    if (!dims) {
      fail(`assets: ${official.file} is not a readable PNG`)
      problems += 1
      continue
    }
    if (dims.width !== official.width || dims.height !== official.height) {
      fail(
        `assets: ${official.file} measured ${dims.width}x${dims.height}, expected ${official.width}x${official.height}`,
      )
      problems += 1
    }
    measured.push({ ...official, bytes: buffer.length, dims: `${dims.width}x${dims.height}` })
  }
  if (problems === 0) {
    ok(`assets: ${measured.length}/${OFFICIAL_ICONS.length} official rasters present with matching PNG dimensions (read-only)`)
  }

  if (measured.length === OFFICIAL_ICONS.length) {
    const sum = measured.reduce((total, icon) => total + icon.bytes, 0)
    gate(`OP-3 budget parse: icon cap ${iconBudget} B, index cap ${indexBudget} B, total cap ${totalBudget} B (proposal; unsigned)`)
    for (const icon of measured) {
      const over = icon.bytes - iconBudget
      const note = over > 0 ? `over icon cap by ${over} B` : "within icon cap"
      gate(`official raster ${icon.file}: ${icon.bytes} B ${icon.dims} -> ${note}`)
    }
    if (sum > iconBudget) {
      gate(`copying all 4 official rasters would add ${sum} B vs ${iconBudget} B icon cap (+${sum - iconBudget} B) and ${sum > totalBudget ? "exceeds" : "fits"} total cap ${totalBudget} B`)
      gate("PWA manifest icon pairing stays gated: no assets copied into ui/ in this lane; needs OP-3/OP-4-approved raster derivatives")
    } else {
      ok(`asset sum ${sum} B within ${iconBudget} B icon cap`)
    }
  }
}

// ---- docs/license-less presence + doc PII scan ------------------------------------
function checkDocs() {
  for (const [file, label] of [[README, "mobile/README.md"], [DOC, "docs/rowser/MOBILE-PREP.md"]]) {
    if (!existsSync(file) || statSync(file).size === 0) fail(`${label}: missing or empty`)
    else ok(`${label}: present (${statSync(file).size} B)`)
  }
  const docPatterns = [
    ["private key block", /-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----/],
    ["email", /[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}/],
    ["GitHub token", /\bgh[pousr]_[A-Za-z0-9_]{20,}\b/],
    ["Google API key", /\bAIza[0-9A-Za-z_-]{35}\b/],
    ["CPF-like value", /\b\d{3}\.\d{3}\.\d{3}-\d{2}\b/],
  ]
  for (const [file, label] of [[README, "mobile/README.md"], [DOC, "docs/rowser/MOBILE-PREP.md"]]) {
    if (!existsSync(file)) continue
    const raw = readFileSync(file, "utf8")
    for (const [name, re] of docPatterns) {
      const match = raw.match(re)
      if (match) fail(`${label}: forbidden ${name}: ${JSON.stringify(match[0].slice(0, 40))}`)
    }
  }
}

// ---- main --------------------------------------------------------------------------
function main() {
  const args = process.argv.slice(2)
  if (args.length > 0) {
    if (args.every((arg) => arg === "--help" || arg === "-h")) {
      console.log(HELP)
      process.exit(0)
    }
    console.error(`unknown argument(s): ${args.join(" ")}\n\n${HELP}`)
    process.exit(1)
  }

  console.log("mobile validate — Rowser mobile V1 prep (templates only, no APK build)")

  readJson(PWA_TEMPLATE, "pwa manifest")
  readJson(TWA_TEMPLATE, "twa manifest")
  readJson(ASSETLINKS_TEMPLATE, "assetlinks")

  for (const [file, label] of [
    [PWA_TEMPLATE, "pwa manifest"],
    [TWA_TEMPLATE, "twa manifest"],
    [ASSETLINKS_TEMPLATE, "assetlinks"],
  ]) {
    if (existsSync(file)) scanTemplateRaw(file, label)
  }

  for (const [file, label, validate] of [
    [PWA_TEMPLATE, "pwa manifest", validatePwa],
    [TWA_TEMPLATE, "twa manifest", validateTwa],
    [ASSETLINKS_TEMPLATE, "assetlinks", validateAssetlinks],
  ]) {
    if (!existsSync(file)) continue
    try {
      validate(JSON.parse(readFileSync(file, "utf8")))
    } catch {
      // JSON parse failure already reported by readJson.
    }
  }

  checkRelayWiring()
  checkOfficialAssets()
  checkDocs()

  for (const entry of entries) {
    const prefix = entry.status === "FAIL" ? "[FAIL]" : entry.status === "gate" ? "[gate]" : entry.status === "info" ? "[info]" : "[ok]"
    console.log(`${prefix} ${entry.message}`)
  }
  const passed = entries.filter((entry) => entry.status === "ok").length
  const gated = entries.filter((entry) => entry.status === "gate").length
  console.log(`summary: ${passed} ok, ${violations} violation(s), ${gated} gated note(s)`)
  if (violations > 0) {
    console.error(`VALIDATION FAILED: ${violations} violation(s)`)
    process.exit(1)
  }
  console.log("VALIDATION PASSED: templates placeholder-only and /ui/-scoped; no APK built or shipped")
}

main()
