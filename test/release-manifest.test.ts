import { afterAll, describe, expect, test } from "bun:test"
import { spawnSync } from "node:child_process"
import { createHash } from "node:crypto"
import fs from "node:fs"
import os from "node:os"
import path from "node:path"

// Spawns scripts/release/manifest.ts against throwaway fixture roots in os.tmpdir().
// Covers discovery/order, hash correctness, --check, refusal cases and write hygiene.
// Stdlib only; no network, no repository state is read or written by the fixtures.

const repoRoot = path.resolve(import.meta.dir, "..")
const script = path.join(repoRoot, "scripts", "release", "manifest.ts")
const sha256 = (text: string) => createHash("sha256").update(text).digest("hex")

const tempDirs: string[] = []
afterAll(() => {
  for (const dir of tempDirs) fs.rmSync(dir, { recursive: true, force: true })
})

function tempRoot(): string {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "release-manifest-"))
  tempDirs.push(dir)
  return dir
}

function write(root: string, rel: string, content: string): string {
  const full = path.join(root, rel)
  fs.mkdirSync(path.dirname(full), { recursive: true })
  fs.writeFileSync(full, content)
  return full
}

function fixture(): string {
  const root = tempRoot()
  write(root, "release/browse-extension-0.4.0.zip", "extension zip bytes\n")
  write(root, "release/ephemeral-rowser-0.4.0.tgz", "launcher tarball bytes\n")
  write(root, "release/ephemeral-rowser-linux-x64-0.4.0.tgz", "platform tarball bytes\n")
  write(root, "rust/dist/linux-x64/rowser", "linux binary bytes\n")
  write(root, "rust/dist/windows-x64/rowser.exe", "windows binary bytes\n")
  // Non-artifacts that discovery must ignore.
  write(root, "release/SHA256SUMS", `${sha256("x")}  browse-extension-0.4.0.zip\n`)
  write(root, "release/staging/junk.txt", "not an artifact\n")
  write(root, "notes.txt", "not discovered\n")
  return root
}

const DISCOVERED = [
  "release/browse-extension-0.4.0.zip",
  "release/ephemeral-rowser-0.4.0.tgz",
  "release/ephemeral-rowser-linux-x64-0.4.0.tgz",
  "rust/dist/linux-x64/rowser",
  "rust/dist/windows-x64/rowser.exe",
]

function run(root: string, args: string[]) {
  return spawnSync(process.execPath, [script, "--root", root, ...args], { cwd: repoRoot, encoding: "utf8" })
}

function expectedBody(root: string, rels: readonly string[]): string {
  return [...rels]
    .sort()
    .map((rel) => `${sha256(fs.readFileSync(path.join(root, rel), "utf8"))}  ${rel}\n`)
    .join("")
}

describe("release-manifest discovery and checking", () => {
  test("--help documents --out/--check/--root and exits 0", () => {
    const help = spawnSync(process.execPath, [script, "--help"], { cwd: repoRoot, encoding: "utf8" })
    expect(help.status, help.stderr).toBe(0)
    expect(help.stdout).toContain("--out")
    expect(help.stdout).toContain("--check")
    expect(help.stdout).toContain("--root")
  })

  test("discovery finds every family, sorted, with correct hashes and no absolute paths", () => {
    const root = fixture()
    const out = path.join(root, "combined.txt")
    const created = run(root, ["--out", out])
    expect(created.status, created.stderr).toBe(0)
    const body = fs.readFileSync(out, "utf8")
    expect(body).toBe(expectedBody(root, DISCOVERED))
    expect(body).not.toContain(root)
    expect(body).not.toContain(os.tmpdir())
    for (const line of body.trimEnd().split("\n")) expect(line).toMatch(/^[0-9a-f]{64}  [^ ]/)
    // Fixture inputs are hashed in place, never modified.
    expect(fs.readFileSync(path.join(root, "release/browse-extension-0.4.0.zip"), "utf8")).toBe("extension zip bytes\n")
  })

  test("manifest is deterministic across runs and goes to stdout without --out", () => {
    const root = fixture()
    const first = run(root, [])
    const second = run(root, [])
    expect(first.status, first.stderr).toBe(0)
    expect(second.status, second.stderr).toBe(0)
    expect(first.stdout).toBe(second.stdout)
    expect(first.stdout).toBe(expectedBody(root, DISCOVERED))
    expect(first.stderr).toContain(`${DISCOVERED.length} entries`)
  })

  test("--check passes a fresh manifest and fails on tampered artifact and tampered hash", () => {
    const root = fixture()
    const out = path.join(root, "combined.txt")
    expect(run(root, ["--out", out]).status).toBe(0)
    expect(run(root, ["--check", out]).status).toBe(0)

    write(root, "release/browse-extension-0.4.0.zip", "extension zip bytes (tampered)\n")
    const tamperedArtifact = run(root, ["--check", out])
    expect(tamperedArtifact.status).toBe(1)
    expect(tamperedArtifact.stderr).toContain("browse-extension-0.4.0.zip")
    expect(tamperedArtifact.stderr).toContain("mismatch")

    const fresh = fixture()
    const freshOut = path.join(fresh, "combined.txt")
    expect(run(fresh, ["--out", freshOut]).status).toBe(0)
    const lines = fs.readFileSync(freshOut, "utf8").split("\n")
    lines[0] = `${lines[0]!.startsWith("0") ? "1" : "0"}${lines[0]!.slice(1)}`
    fs.writeFileSync(freshOut, lines.join("\n"))
    const tamperedHash = run(fresh, ["--check", freshOut])
    expect(tamperedHash.status).toBe(1)
    expect(tamperedHash.stderr).toContain("mismatch")
  })

  test("explicit paths and directory expansion are sorted regardless of input order", () => {
    const root = fixture()
    const reversed = run(root, ["--", ...[...DISCOVERED].reverse()])
    expect(reversed.status, reversed.stderr).toBe(0)
    expect(reversed.stdout).toBe(expectedBody(root, DISCOVERED))

    const inputs = tempRoot()
    write(inputs, "bag/b.txt", "b\n")
    write(inputs, "bag/a.txt", "a\n")
    write(inputs, "bag/sub/c.txt", "c\n")
    const expanded = run(inputs, ["--", "bag"])
    expect(expanded.status, expanded.stderr).toBe(0)
    expect(expanded.stdout).toBe(expectedBody(inputs, ["bag/a.txt", "bag/b.txt", "bag/sub/c.txt"]))
  })

  test("empty discovery, malformed manifest and missing files fail closed", () => {
    const empty = run(tempRoot(), [])
    expect(empty.status).toBe(1)
    expect(empty.stderr).toContain("no artifacts")

    const root = fixture()
    const missing = run(root, ["--", "release/does-not-exist.zip"])
    expect(missing.status).toBe(1)
    expect(missing.stderr).toContain("missing")

    const bad = path.join(root, "bad.txt")
    fs.writeFileSync(bad, "not a manifest line\n")
    const malformed = run(root, ["--check", bad])
    expect(malformed.status).toBe(1)
    expect(malformed.stderr).toContain("relative-path")
  })
})

describe("release-manifest refusals", () => {
  test("duplicate explicit paths are refused and --out is left untouched", () => {
    const root = fixture()
    const out = path.join(root, "combined.txt")
    fs.writeFileSync(out, "sentinel manifest\n")
    const zip = "release/browse-extension-0.4.0.zip"
    const runDup = run(root, ["--out", out, "--", zip, zip])
    expect(runDup.status).toBe(1)
    expect(runDup.stderr).toContain("duplicate")
    expect(fs.readFileSync(out, "utf8")).toBe("sentinel manifest\n")

    const overlap = run(root, ["--", "release", zip])
    expect(overlap.status).toBe(1)
    expect(overlap.stderr).toContain("duplicate")
  })

  test("paths outside --root are refused (relative escape, absolute, and in --check)", () => {
    const root = fixture()
    const outside = tempRoot()
    write(outside, "outside.txt", "outside\n")

    const escape = run(root, ["--", "../outside.txt"])
    expect(escape.status).toBe(1)
    expect(escape.stderr).toContain("outside --root")

    const absolute = run(root, ["--", path.join(outside, "outside.txt")])
    expect(absolute.status).toBe(1)
    expect(absolute.stderr).toContain("outside --root")

    const sneaky = path.join(root, "sneaky.txt")
    fs.writeFileSync(sneaky, `${sha256("outside\n")}  ../outside.txt\n`)
    const checked = run(root, ["--check", sneaky])
    expect(checked.status).toBe(1)
    expect(checked.stderr).toContain("outside")
  })

  test("symlinked files and symlinked path components are refused", () => {
    const root = fixture()
    const outside = tempRoot()
    const secret = write(outside, "secret.txt", "outside bytes\n")
    fs.symlinkSync(secret, path.join(root, "release", "browse-extension-evil.zip"))
    const linkedFile = run(root, ["--", "release/browse-extension-evil.zip"])
    expect(linkedFile.status).toBe(1)
    expect(linkedFile.stderr).toContain("symbolic link")

    const linkedManifest = path.join(root, "linked.txt")
    fs.writeFileSync(linkedManifest, `${sha256("outside bytes\n")}  release/browse-extension-evil.zip\n`)
    expect(run(root, ["--check", linkedManifest]).status).toBe(1)

    write(outside, "dir/file.txt", "nested outside\n")
    fs.symlinkSync(path.join(outside, "dir"), path.join(root, "linkdir"))
    const linkedComponent = run(root, ["--", "linkdir/file.txt"])
    expect(linkedComponent.status).toBe(1)
    expect(linkedComponent.stderr).toContain("symbolic link")
    // Discovery also refuses a symlinked artifact instead of hashing through it.
    const discovered = run(root, [])
    expect(discovered.status).toBe(1)
    expect(discovered.stderr).toContain("symbolic link")
  })

  test("--out never overwrites an input artifact or an unrelated file, and leaves no temp file", () => {
    const root = fixture()
    const zip = path.join(root, "release", "browse-extension-0.4.0.zip")
    const before = fs.readFileSync(zip, "utf8")
    const overwrite = run(root, ["--out", zip])
    expect(overwrite.status).toBe(1)
    expect(overwrite.stderr).toContain("overwrite input artifact")
    expect(fs.readFileSync(zip, "utf8")).toBe(before)

    const sentinel = path.join(root, "keep.txt")
    fs.writeFileSync(sentinel, "keep me\n")
    const out = path.join(root, "combined.txt")
    expect(run(root, ["--out", out]).status).toBe(0)
    expect(fs.readFileSync(sentinel, "utf8")).toBe("keep me\n")
    // Regenerating over our own manifest is the one allowed replace, and it is atomic.
    const firstBody = fs.readFileSync(out, "utf8")
    expect(run(root, ["--out", out]).status).toBe(0)
    expect(fs.readFileSync(out, "utf8")).toBe(firstBody)
    const leftovers = fs.readdirSync(root).filter((name) => name.includes(".tmp-"))
    expect(leftovers).toEqual([])
  })

  test("mutually exclusive and misplaced flags are usage errors", () => {
    const root = fixture()
    const both = run(root, ["--out", path.join(root, "x.txt"), "--check", path.join(root, "y.txt")])
    expect(both.status).toBe(2)
    const checkWithPaths = run(root, ["--check", path.join(root, "y.txt"), "--", "release"])
    expect(checkWithPaths.status).toBe(2)
  })
})

describe("release-manifest hygiene", () => {
  test("script source uses stdlib only: no network calls or imports", () => {
    const source = fs.readFileSync(script, "utf8")
    for (const banned of ["fetch(", "node:http", "node:https", "node:net", 'from "bun"', "Bun.", "http://", "https://"])
      expect(source, banned).not.toContain(banned)
    for (const allowed of ['from "node:crypto"', 'from "node:fs"', 'from "node:path"', 'from "node:util"'])
      expect(source, allowed).toContain(allowed)
  })

  test("unit surface: sha256File and parseManifestText agree with crypto", async () => {
    const mod = await import("../scripts/release/manifest.ts")
    const root = fixture()
    const zip = path.join(root, "release", "browse-extension-0.4.0.zip")
    expect(await mod.sha256File(zip)).toBe(sha256("extension zip bytes\n"))
    const parsed = mod.parseManifestText(`${sha256("a")}  release/a.zip\n`)
    expect(parsed.problems).toEqual([])
    expect(parsed.entries).toEqual([{ sha256: sha256("a"), rel: "release/a.zip" }])
    expect(mod.parseManifestText("junk\n").problems.length).toBeGreaterThan(0)
    expect(mod.isInside("/a/b", "/a/b/c")).toBe(true)
    expect(mod.isInside("/a/b", "/a/bc")).toBe(false)
  })
})
