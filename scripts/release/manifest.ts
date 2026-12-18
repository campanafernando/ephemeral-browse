// Combined local (unsigned) release manifest over the existing artifact families:
//   extension zip      release/browse-extension-*.zip
//   npm launcher       release/ephemeral-rowser-*.tgz   (also matches platform tarballs)
//   platform tarballs  release/ephemeral-rowser-<target>-*.tgz  (same glob, when present)
//   release binaries   rust/dist/<target>/rowser[.exe]   (when rust/dist is present)
// The manifest is deterministic local evidence only: `<sha256>  <relative-path>` lines
// (two spaces, coreutils `sha256sum -c` compatible), paths relative to --root with `/`
// separators, sorted bytewise by relative path, LF endings and a trailing newline.
// There is no header, timestamp, host path or version stamp in the manifest content.
// No signing, publishing or network access happens here; artifacts are hashed in place
// (never copied, moved or deleted) and backups are never touched.
//
//   bun scripts/release/manifest.ts --help
//   bun scripts/release/manifest.ts [--root <dir>] --out <file>          # discovery mode
//   bun scripts/release/manifest.ts [--root <dir>] --out <file> -- <path>...  # explicit files/dirs
//   bun scripts/release/manifest.ts [--root <dir>] --check <manifest>    # verify hashes
//   bun scripts/release/manifest.ts [--root <dir>] [-- <path>...]        # manifest to stdout
//
// --root defaults to the repository root (two levels above scripts/release/).
// Explicit paths are files or directories under --root; relative paths resolve under
// --root (not the cwd), absolute paths must lie inside --root. --out resolves under
// the cwd; keep it in a gitignored/explicit out dir (e.g. release/) and never point
// it at an input artifact. Fails closed (exit 1) on missing, duplicate, absolute or
// `..`-escaping paths, symlinks in any input path component, paths escaping --root,
// malformed manifest lines and hash mismatches. Writes are atomic (temp file in the
// same directory, then rename) and replace only --out itself.
import { createHash, randomBytes } from "node:crypto"
import { createReadStream } from "node:fs"
import { lstat, readdir, readFile, realpath, rename, rm, writeFile } from "node:fs/promises"
import path from "node:path"
import { fileURLToPath } from "node:url"
import { parseArgs } from "node:util"

export const USAGE = `usage:
  bun scripts/release/manifest.ts --help
  bun scripts/release/manifest.ts [--root <dir>] --out <file> [-- <path>...]
  bun scripts/release/manifest.ts [--root <dir>] --check <manifest>
  bun scripts/release/manifest.ts [--root <dir>] [-- <path>...]

  With no paths, discovers the release families under --root (default: the
  repository root): release/browse-extension-*.zip, release/ephemeral-rowser-*.tgz
  (launcher and, when present, platform tarballs) and rust/dist/<target>/rowser[.exe].
  Explicit paths are files or directories under --root; directories expand
  recursively. Output lines are "<sha256>  <relative-path>" sorted by relative
  path. --out writes atomically (never over an input artifact); without --out the
  manifest goes to stdout. --check re-hashes every listed file under --root.
  Unsigned and local-only: no signing, publishing, network or artifact copies.`

/** Streams a file into a lowercase hex SHA-256 without loading it whole. */
export function sha256File(file: string): Promise<string> {
  return new Promise((resolve, reject) => {
    const hash = createHash("sha256")
    const stream = createReadStream(file)
    stream.on("error", reject)
    stream.on("data", (chunk) => hash.update(chunk))
    stream.on("end", () => resolve(hash.digest("hex")))
  })
}

/** True when `candidate` is `root` itself or lies under it (lexical, separator-aware). Absolute inputs only. */
export function isInside(root: string, candidate: string): boolean {
  const rel = path.relative(root, candidate)
  return rel === "" || (!rel.startsWith(`..${path.sep}`) && rel !== ".." && !path.isAbsolute(rel))
}

const toPosix = (value: string) => value.split(path.sep).join("/")

/** Problems with a manifest-relative path: it must be canonical, relative and representable in sha256sum text. */
export function relativePathProblems(rel: string): string[] {
  if (!rel) return ["empty path"]
  if (path.isAbsolute(rel) || rel.startsWith("/") || rel.startsWith("\\") || /^[A-Za-z]:/.test(rel)) return [`absolute path ${JSON.stringify(rel)}`]
  if (rel.includes("\\")) return [`backslash in path ${JSON.stringify(rel)} (use / separators)`]
  if (/[\u0000-\u001f\u007f]/.test(rel)) return [`control character in path ${JSON.stringify(rel)}`]
  if (rel !== rel.trim()) return [`leading/trailing space in path ${JSON.stringify(rel)}`]
  const segments = rel.split("/")
  if (segments.some((segment) => segment === "")) return [`empty segment in path ${JSON.stringify(rel)}`]
  if (segments.some((segment) => segment === "." || segment === "..")) return [`non-canonical segment in path ${JSON.stringify(rel)}`]
  return []
}

export type ManifestEntry = { sha256: string; rel: string }

/** Parses manifest text (`<sha256>  <rel>` per line); collects problems instead of throwing. */
export function parseManifestText(text: string): { entries: ManifestEntry[]; problems: string[] } {
  const problems: string[] = []
  const entries: ManifestEntry[] = []
  const seen = new Set<string>()
  const lines = text.split(/\r?\n/)
  // A trailing newline yields one final empty element; blank lines elsewhere are ignored, never verified.
  for (const [index, line] of lines.entries()) {
    if (line === "") continue
    const match = /^([0-9a-fA-F]{64})(?:  | \*)(.+)$/.exec(line)
    if (!match) {
      problems.push(`line ${index + 1}: not "<sha256>  <relative-path>": ${JSON.stringify(line)}`)
      continue
    }
    const sha256 = match[1]!.toLowerCase()
    const rel = match[2]!
    for (const problem of relativePathProblems(rel)) problems.push(`line ${index + 1}: ${problem}`)
    if (seen.has(rel)) problems.push(`line ${index + 1}: duplicate path ${JSON.stringify(rel)}`)
    seen.add(rel)
    entries.push({ sha256, rel })
  }
  if (!entries.length) problems.push("manifest has no entries")
  return { entries, problems }
}

/** Real path of --root (the directory itself may be a symlink; inputs under it may not). */
async function resolveRoot(rootArg: string | undefined): Promise<string> {
  const lexical = rootArg ? path.resolve(rootArg) : path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..")
  const target = await realpath(lexical).catch(async () => path.resolve(lexical))
  const info = await lstat(target).catch(() => undefined)
  if (!info?.isDirectory()) throw new Error(`--root ${JSON.stringify(rootArg ?? ".")} is not an existing directory`)
  return target
}

/** Fails closed when any component of `rel` under `rootReal` is a symlink, or the real path escapes `rootReal`. */
async function inputProblems(rootReal: string, rel: string): Promise<string[]> {
  const problems: string[] = []
  const segments = rel.split("/")
  let current = rootReal
  for (const segment of segments) {
    current = path.join(current, segment)
    const info = await lstat(current).catch(() => undefined)
    if (!info) {
      problems.push(`${rel}: missing`)
      return problems
    }
    if (info.isSymbolicLink()) problems.push(`${rel}: symbolic link in path (${segments.join("/")})`)
  }
  if (!problems.length) {
    const real = await realpath(path.join(rootReal, rel)).catch(() => undefined)
    if (!real || !isInside(rootReal, real) || real === rootReal) problems.push(`${rel}: resolves outside --root`)
  }
  return problems
}

/** Recursive walk of one directory (sorted entries); refuses symlinks and non-regular files. */
async function walkDirectory(rootReal: string, relDir: string, out: string[], problems: string[]): Promise<void> {
  const abs = relDir ? path.join(rootReal, relDir) : rootReal
  let entries
  try {
    entries = await readdir(abs, { withFileTypes: true })
  } catch {
    problems.push(`${relDir || "."}: cannot read directory`)
    return
  }
  entries.sort((a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0))
  for (const entry of entries) {
    const rel = relDir ? `${relDir}/${entry.name}` : entry.name
    if (entry.isSymbolicLink()) problems.push(`${rel}: symbolic link in path (${rel})`)
    else if (entry.isDirectory()) await walkDirectory(rootReal, rel, out, problems)
    else if (entry.isFile()) out.push(rel)
    else problems.push(`${rel}: not a regular file`)
  }
}

/** Discovery over the existing families; missing family dirs are fine, symlinked artifacts are not. */
async function discover(rootReal: string, problems: string[]): Promise<string[]> {
  const found: string[] = []
  const releaseAbs = path.join(rootReal, "release")
  const releaseInfo = await lstat(releaseAbs).catch(() => undefined)
  if (releaseInfo) {
    if (releaseInfo.isSymbolicLink()) problems.push("release: symbolic link in path (release/)")
    else if (!releaseInfo.isDirectory()) problems.push("release: not a directory")
    else {
      const names = (await readdir(releaseAbs).catch(() => [])).sort()
      for (const name of names) {
        if (!/^browse-extension-.*\.zip$/.test(name) && !/^ephemeral-rowser-.*\.tgz$/.test(name)) continue
        const rel = `release/${name}`
        const info = await lstat(path.join(rootReal, rel)).catch(() => undefined)
        if (!info) problems.push(`${rel}: missing`)
        else if (info.isSymbolicLink()) problems.push(`${rel}: symbolic link in path (${rel})`)
        else if (!info.isFile()) problems.push(`${rel}: not a regular file`)
        else found.push(rel)
      }
    }
  }
  const distAbs = path.join(rootReal, "rust", "dist")
  const distInfo = await lstat(distAbs).catch(() => undefined)
  if (distInfo) {
    if (distInfo.isSymbolicLink()) problems.push("rust/dist: symbolic link in path (rust/dist/)")
    else if (!distInfo.isDirectory()) problems.push("rust/dist: not a directory")
    else {
      const names = (await readdir(distAbs).catch(() => [])).sort()
      for (const name of names) {
        const dirRel = `rust/dist/${name}`
        const dirInfo = await lstat(path.join(rootReal, dirRel)).catch(() => undefined)
        if (!dirInfo) continue
        if (dirInfo.isSymbolicLink()) {
          problems.push(`${dirRel}: symbolic link in path (${dirRel})`)
          continue
        }
        if (!dirInfo.isDirectory()) continue
        for (const exe of (await readdir(path.join(rootReal, dirRel)).catch(() => [])).sort()) {
          if (exe !== "rowser" && exe !== "rowser.exe") continue
          const rel = `${dirRel}/${exe}`
          const info = await lstat(path.join(rootReal, rel)).catch(() => undefined)
          if (!info) continue
          if (info.isSymbolicLink()) problems.push(`${rel}: symbolic link in path (${rel})`)
          else if (!info.isFile()) problems.push(`${rel}: not a regular file`)
          else found.push(rel)
        }
      }
    }
  }
  return found
}

/** Expands explicit file/dir inputs (relative to --root, or absolute inside it) into relative file paths. */
async function collectExplicit(rootReal: string, inputs: readonly string[], problems: string[]): Promise<string[]> {
  const found: string[] = []
  for (const input of inputs) {
    if (!input) {
      problems.push("empty path")
      continue
    }
    const lexical = path.isAbsolute(input) ? path.resolve(input) : path.resolve(rootReal, input)
    if (!isInside(rootReal, lexical) || lexical === rootReal) {
      problems.push(`${input}: outside --root`)
      continue
    }
    const rel = toPosix(path.relative(rootReal, lexical))
    for (const problem of relativePathProblems(rel)) problems.push(`${input}: ${problem}`)
    const infoProblems = await inputProblems(rootReal, rel)
    if (infoProblems.length) {
      problems.push(...infoProblems.map((problem) => problem))
      continue
    }
    const info = await lstat(lexical)
    if (info.isDirectory()) await walkDirectory(rootReal, rel, found, problems)
    else if (info.isFile()) found.push(rel)
    else problems.push(`${rel}: not a regular file`)
  }
  return found
}

/** Sorted, de-duplicated entry list plus duplicate problems; hashing happens only after validation. */
function sortAndCheckDuplicates(rels: readonly string[], problems: string[]): string[] {
  const seen = new Map<string, number>()
  for (const rel of rels) seen.set(rel, (seen.get(rel) ?? 0) + 1)
  for (const [rel, count] of [...seen.entries()].sort()) if (count > 1) problems.push(`${rel}: duplicate path (${count} times)`)
  return [...new Set(rels)].sort((a, b) => (a < b ? -1 : a > b ? 1 : 0))
}

/** Hashes each relative file and formats the manifest body (no header, no timestamp). */
async function buildManifest(rootReal: string, rels: readonly string[]): Promise<{ body: string; totalBytes: number }> {
  const lines: string[] = []
  let totalBytes = 0
  for (const rel of rels) {
    const abs = path.join(rootReal, rel)
    const info = await lstat(abs)
    totalBytes += info.size
    lines.push(`${await sha256File(abs)}  ${rel}`)
  }
  return { body: lines.length ? `${lines.join("\n")}\n` : "", totalBytes }
}

/** Atomic replace of --out only: temp file (exclusive create) in the same directory, then rename. */
async function atomicWrite(outAbs: string, body: string): Promise<void> {
  const dir = path.dirname(outAbs)
  const tmp = path.join(dir, `.${path.basename(outAbs)}.tmp-${process.pid}-${randomBytes(6).toString("hex")}`)
  try {
    await writeFile(tmp, body, { encoding: "utf8", mode: 0o644, flag: "wx" })
    await rename(tmp, outAbs)
  } finally {
    await rm(tmp, { force: true }).catch(() => undefined)
  }
}

async function runCheck(rootReal: string, manifestArg: string): Promise<number> {
  const problems: string[] = []
  const manifestAbs = path.resolve(manifestArg)
  const info = await lstat(manifestAbs).catch(() => undefined)
  if (!info) problems.push(`${path.basename(manifestAbs)}: missing manifest`)
  else if (info.isSymbolicLink()) problems.push(`${path.basename(manifestAbs)}: manifest is a symbolic link`)
  else if (!info.isFile()) problems.push(`${path.basename(manifestAbs)}: manifest is not a regular file`)
  if (problems.length) {
    for (const problem of problems) console.error(`✗ ${problem}`)
    return 1
  }
  const text = await readFile(manifestAbs, "utf8")
  const parsed = parseManifestText(text)
  problems.push(...parsed.problems)
  for (const entry of parsed.entries) {
    if (relativePathProblems(entry.rel).length) continue
    const pathProblems = await inputProblems(rootReal, entry.rel)
    if (pathProblems.length) {
      problems.push(...pathProblems)
      continue
    }
    const actual = await sha256File(path.join(rootReal, entry.rel)).catch(() => "")
    if (!actual) problems.push(`${entry.rel}: cannot read file`)
    else if (actual !== entry.sha256) problems.push(`${entry.rel}: SHA-256 mismatch (manifest ${entry.sha256}, actual ${actual})`)
  }
  if (problems.length) {
    for (const problem of problems) console.error(`✗ ${problem}`)
    return 1
  }
  console.log(`✓ manifest OK: ${parsed.entries.length} entries verified (${path.basename(manifestAbs)})`)
  return 0
}

async function main(): Promise<number> {
  let values: { root?: string; out?: string; check?: string; help?: boolean }
  let positionals: string[]
  try {
    const parsed = parseArgs({
      allowPositionals: true,
      options: { root: { type: "string" }, out: { type: "string" }, check: { type: "string" }, help: { type: "boolean", short: "h" } },
    })
    values = parsed.values as { root?: string; out?: string; check?: string; help?: boolean }
    positionals = parsed.positionals
  } catch (error) {
    console.error(`✗ ${(error as Error).message}\n\n${USAGE}`)
    return 2
  }
  if (values.help) {
    console.log(USAGE)
    return 0
  }
  if (values.out && values.check) {
    console.error(`✗ --out and --check are mutually exclusive\n\n${USAGE}`)
    return 2
  }
  if (values.check && positionals.length) {
    console.error(`✗ --check takes no input paths (the manifest lists them)\n\n${USAGE}`)
    return 2
  }

  let rootReal: string
  try {
    rootReal = await resolveRoot(values.root)
  } catch (error) {
    console.error(`✗ ${(error as Error).message}`)
    return 1
  }

  if (values.check) return runCheck(rootReal, values.check)

  const problems: string[] = []
  const collected = positionals.length ? await collectExplicit(rootReal, positionals, problems) : await discover(rootReal, problems)
  const rels = sortAndCheckDuplicates(collected, problems)
  if (!rels.length && !problems.length) problems.push("no artifacts found (discovery found no release files; pass explicit paths or build first)")
  if (problems.length) {
    for (const problem of problems) console.error(`✗ ${problem}`)
    return 1
  }

  const outAbs = values.out ? path.resolve(values.out) : undefined
  if (outAbs) {
    const outInfo = await lstat(outAbs).catch(() => undefined)
    if (outInfo?.isSymbolicLink()) {
      console.error(`✗ ${path.basename(outAbs)}: --out is a symbolic link`)
      return 1
    }
    if (outInfo && !outInfo.isFile()) {
      console.error(`✗ ${path.basename(outAbs)}: --out exists and is not a regular file`)
      return 1
    }
    const outReal = outInfo ? await realpath(outAbs).catch(() => outAbs) : outAbs
    const dirInfo = await lstat(path.dirname(outAbs)).catch(() => undefined)
    if (!dirInfo?.isDirectory()) {
      console.error(`✗ ${path.basename(outAbs)}: --out directory does not exist`)
      return 1
    }
    for (const rel of rels) {
      const inputAbs = path.join(rootReal, rel)
      if (outAbs === inputAbs || outReal === inputAbs) {
        console.error(`✗ ${path.basename(outAbs)}: --out would overwrite input artifact ${rel}`)
        return 1
      }
    }
  }

  const { body, totalBytes } = await buildManifest(rootReal, rels)
  if (outAbs) {
    await atomicWrite(outAbs, body)
    console.log(`✓ release-manifest: ${rels.length} entries, ${totalBytes} B -> ${path.basename(outAbs)}`)
    return 0
  }
  process.stdout.write(body)
  console.error(`release-manifest: ${rels.length} entries, ${totalBytes} B`)
  return 0
}

const isMain = (() => {
  try {
    return Boolean(process.argv[1]) && path.resolve(process.argv[1]!) === fileURLToPath(import.meta.url)
  } catch {
    return false
  }
})()

if (isMain) {
  main()
    .then((code) => process.exit(code))
    .catch((error: unknown) => {
      console.error(`✗ ${(error as Error).message}`)
      process.exit(1)
    })
}
