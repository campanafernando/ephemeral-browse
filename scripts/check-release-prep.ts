// Local release-preparation checks (no network, no installs, no build):
//   node --experimental-strip-types scripts/check-release-prep.ts
// Checks release.sh reproducibility markers, workflow order and dry-run-only invariants, and secret
// patterns over the release-owned files. Textual YAML checks only; there is no YAML dependency here.
import { spawnSync } from "node:child_process"
import { readFileSync, statSync } from "node:fs"
import path from "node:path"
import { fileURLToPath } from "node:url"

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..")
const problems: string[] = []
const read = (rel: string): string => readFileSync(path.join(root, rel), "utf8")
const expect = (condition: boolean, message: string): void => {
  if (!condition) problems.push(message)
}
const before = (text: string, first: string, second: string, label: string): void => {
  const a = text.indexOf(first)
  const b = text.indexOf(second)
  expect(a !== -1, `${label}: missing ${JSON.stringify(first)}`)
  expect(b !== -1, `${label}: missing ${JSON.stringify(second)}`)
  if (a !== -1 && b !== -1) expect(a < b, `${label}: ${JSON.stringify(first)} must precede ${JSON.stringify(second)}`)
}

// release.sh: executable, shebang, shell syntax, reproducibility markers and manifest.
const shRel = "rust/script/release.sh"
const shPath = path.join(root, shRel)
const mode = statSync(shPath).mode
expect((mode & 0o111) !== 0, `${shRel}: not executable`)
const sh = read(shRel)
expect(sh.startsWith("#!/bin/sh\n"), `${shRel}: expected #!/bin/sh shebang`)
for (const marker of [
  "--locked",
  "SOURCE_DATE_EPOCH",
  "BROWSE_BUILD_ID",
  "BROWSE_VERSION",
  "remap-path-prefix",
  "git log -1 --format=%ct",
  "SHA256SUMS",
  "cargo zigbuild",
  "cargo xwin build",
]) {
  expect(sh.includes(marker), `${shRel}: missing ${JSON.stringify(marker)}`)
}
const syntax = spawnSync("bash", ["-n", shPath], { encoding: "utf8" })
expect(syntax.status === 0, `${shRel}: bash -n failed: ${(syntax.stderr || "").trim()}`)

// Workflow textual YAML sanity and SHA-pinned actions.
function yamlChecks(rel: string, text: string): void {
  expect(!/^\t/m.test(text), `${rel}: tab indentation`)
  expect(text.endsWith("\n"), `${rel}: missing trailing newline`)
  for (const key of ["name:", "on:", "permissions:", "jobs:"]) {
    expect(new RegExp(`^${key}`, "m").test(text), `${rel}: missing top-level ${key}`)
  }
  for (const [index, line] of text.split("\n").entries()) {
    if (line.trim() === "" || line.trimStart().startsWith("#")) continue
    const indent = line.length - line.trimStart().length
    expect(indent % 2 === 0, `${rel}:${index + 1}: odd indentation ${indent}`)
    const uses = /^\s*(?:-\s*)?uses:\s*(\S+)/.exec(line)
    if (uses) {
      const ref = uses[1]!.replace(/^["']|["']$/g, "")
      expect(/^[^@\s]+@[0-9a-f]{40}$/.test(ref), `${rel}:${index + 1}: action ${ref} is not pinned to a 40-hex commit`)
    }
  }
}

const ciRel = ".github/workflows/ci.yml"
const ci = read(ciRel)
yamlChecks(ciRel, ci)
expect(/^permissions:\n  contents: read$/m.test(ci), `${ciRel}: permissions must be contents: read`)
before(ci, "run: bun run build:ui", "run: bun test ./test", ciRel)
before(ci, "run: bun run build:ui", "run: bun run release:check", ciRel)
before(ci, "run: bun test ./test", "run: bun run release:check", ciRel)

const releaseRel = ".github/workflows/release.yml"
const release = read(releaseRel)
yamlChecks(releaseRel, release)
expect(/^permissions:\n  contents: read$/m.test(release), `${releaseRel}: permissions must be contents: read`)
expect(/^  workflow_dispatch:$/m.test(release), `${releaseRel}: must be workflow_dispatch only`)
expect(!/^  (?:push|pull_request|schedule):/m.test(release), `${releaseRel}: unexpected automatic trigger`)
expect(!/\bsecrets\.[A-Za-z_]/.test(release), `${releaseRel}: references a workflow secret`)
expect(/Reject a publishing dispatch/.test(release) && /inputs\.bump != 'check'/.test(release), `${releaseRel}: missing publish-dispatch rejection`)
before(release, "run: bun run build:ui", "run: bun run release:check", releaseRel)

const perfRel = ".github/workflows/perf.yml"
const perf = read(perfRel)
yamlChecks(perfRel, perf)
expect(/^permissions:\n  contents: read$/m.test(perf), `${perfRel}: permissions must be contents: read`)
expect(!/\bsecrets\.[A-Za-z_]/.test(perf), `${perfRel}: references a workflow secret`)
const perfUi = perf.indexOf("bun run build:ui")
const perfCargo = perf.indexOf("cargo build --release --locked")
expect(perfUi !== -1 && perfCargo !== -1 && perfUi < perfCargo, `${perfRel}: build:ui must precede the first cargo build`)
if (perfUi !== -1 && perfCargo !== -1) {
  const perfUi2 = perf.indexOf("bun run build:ui", perfUi + 1)
  const perfCargo2 = perf.indexOf("cargo build --release --locked", perfCargo + 1)
  expect(perfUi2 !== -1 && perfCargo2 !== -1 && perfUi2 < perfCargo2, `${perfRel}: build:ui must precede the head cargo build`)
}

// Secret patterns over the release surface (the validator itself is not scanned).
const secretPatterns: ReadonlyArray<readonly [string, RegExp]> = [
  ["private key block", /-----BEGIN [A-Z ]*PRIVATE KEY-----/],
  ["GitHub token", /\b(?:ghp|gho|ghu|ghs|ghr)_[A-Za-z0-9]{20,}/],
  ["GitHub fine-grained token", /\bgithub_pat_[A-Za-z0-9_]{20,}/],
  ["AWS access key", /\bAKIA[0-9A-Z]{16}\b/],
  ["npm token", /\bnpm_[A-Za-z0-9]{20,}/],
  ["workflow secrets context", /\bsecrets\.[A-Za-z_]/],
]
for (const rel of [shRel, ciRel, releaseRel, perfRel, "RELEASING.md", "docs/rowser/RELEASE-PREP.md"]) {
  const text = read(rel)
  for (const [label, pattern] of secretPatterns) expect(!pattern.test(text), `${rel}: ${label} pattern matched`)
}

if (problems.length > 0) {
  for (const problem of problems) console.error(`✗ ${problem}`)
  process.exit(1)
}
console.log("✓ release-prep checks passed")
