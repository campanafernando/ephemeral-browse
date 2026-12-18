// One source of truth for the P0 shell bundle budget and the ui-dist validator used by
// release-check.ts and test/ui-shell.test.ts. The budget is the proposed ceiling in
// docs/rowser/research/FRONTEND-MINIMAL-TOUCH.md §5 (OP-3 pending operator sign-off).
import { existsSync, readFileSync, readdirSync } from "node:fs"
import path from "node:path"

/** Raw-byte ceilings for rust/crates/browse-relay/ui-dist (ui-build.json itself is evidence, not shipped). */
export const UI_BUDGET = {
  index: 8 * 1024,
  css: 32 * 1024,
  js: 200 * 1024,
  icons: 16 * 1024,
  total: 256 * 1024,
} as const

export type UiBudget = typeof UI_BUDGET
export type UiCategory = "index" | "css" | "js" | "icons" | "other"
export type UiFile = { path: string; bytes: number; symlink?: boolean }
export type UiBuild = { build: string; version: string; files: UiFile[]; totalBytes: number }

/** The evidence file release-check reads; never served by the relay. */
export const UI_EVIDENCE_FILE = "ui-build.json"
/** Extensions the relay's asset allowlist accepts (FRONTEND-MINIMAL-TOUCH.md §5). */
export const UI_ALLOWED_EXTENSIONS = [".html", ".js", ".css", ".png", ".svg", ".json", ".webmanifest"] as const

/** Which budget category a ui-dist file counts against. */
export function uiCategory(file: string): UiCategory {
  const ext = path.extname(file).toLowerCase()
  if (file === "index.html") return "index"
  if (ext === ".css") return "css"
  if (ext === ".js") return "js"
  if (ext === ".png" || ext === ".svg") return "icons"
  return "other"
}

/** Measured bytes per category (total excludes the ui-build.json evidence file). */
export function uiBytes(files: UiFile[]): Record<UiCategory | "total", number> {
  const sums: Record<UiCategory | "total", number> = { index: 0, css: 0, js: 0, icons: 0, other: 0, total: 0 }
  for (const file of files) {
    if (file.path === UI_EVIDENCE_FILE) continue
    const category = uiCategory(file.path)
    sums[category] += file.bytes
    sums.total += file.bytes
  }
  return sums
}

const isRecord = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null && !Array.isArray(value)
const isUiFile = (value: unknown): value is UiFile =>
  isRecord(value) && typeof value.path === "string" && Number.isInteger(value.bytes) && (value.bytes as number) >= 0
const isSafeRelative = (file: string) => !path.isAbsolute(file) && !file.split("/").includes("..") && !file.includes("\\")

/** Local references a served index may make: hash fragments and /ui/ assets. Anything else is a problem. */
function indexReferences(indexHtml: string): { assets: string[]; problems: string[] } {
  const assets: string[] = []
  const problems: string[] = []
  for (const match of indexHtml.matchAll(/(?:href|src)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))/gi)) {
    const value = match[1] ?? match[2] ?? match[3] ?? ""
    if (value.startsWith("#")) continue
    if (value.startsWith("/ui/assets/")) {
      assets.push(value.slice("/ui/".length))
      continue
    }
    problems.push(`index.html references ${JSON.stringify(value)}; only #fragments and /ui/assets/ are allowed`)
  }
  return { assets, problems }
}

/**
 * Pure validator for the built shell. `files` are the measured ui-dist entries (including
 * ui-build.json when present), `build` is the parsed evidence file (undefined when missing) and
 * `indexHtml` the built index (null when absent).
 */
export function uiProblems(input: { files: UiFile[]; build: unknown; indexHtml: string | null; expectedVersion: string; budget?: UiBudget }): string[] {
  const problems: string[] = []
  const budget = input.budget ?? UI_BUDGET
  const shipped = input.files.filter((file) => file.path !== UI_EVIDENCE_FILE)
  const measured = new Map(shipped.map((file) => [file.path, file.bytes]))

  for (const file of input.files) {
    if (!isSafeRelative(file.path)) problems.push(`ui-dist file path is not a safe relative path: ${JSON.stringify(file.path)}`)
    if (file.path.split("/").some((part) => part.startsWith("."))) problems.push(`ui-dist contains a hidden path: ${file.path}`)
    if (file.symlink) problems.push(`ui-dist contains a symlink: ${file.path}`)
    if (path.extname(file.path).toLowerCase() === ".map") problems.push(`ui-dist contains a source map: ${file.path}`)
    if ((file.path.toLowerCase().split("/").pop() ?? "") === "relay-pairing.json") problems.push(`ui-dist contains relay-pairing.json: ${file.path}`)
    const ext = path.extname(file.path).toLowerCase()
    if (!(UI_ALLOWED_EXTENSIONS as readonly string[]).includes(ext)) problems.push(`ui-dist file has a non-allowlisted extension: ${file.path}`)
  }

  if (!measured.has("index.html")) problems.push("ui-dist/index.html is missing")
  if (input.indexHtml === null || input.indexHtml.trim() === "") {
    problems.push("ui-dist/index.html is empty")
  } else {
    if (/data-ui-fallback\s*=\s*["']?1/.test(input.indexHtml)) problems.push("index.html is the ui-fallback placeholder (data-ui-fallback=\"1\"); run `bun run build:ui`")
    const refs = indexReferences(input.indexHtml)
    problems.push(...refs.problems)
    for (const asset of refs.assets) {
      if (!measured.has(asset)) problems.push(`index.html references ${asset}, which is not in ui-dist`)
    }
  }

  const bytes = uiBytes(shipped)
  for (const category of ["index", "css", "js", "icons"] as const) {
    if (bytes[category] > budget[category]) problems.push(`${category} is ${bytes[category]} B, over the ${budget[category]} B budget`)
  }
  if (bytes.total > budget.total) problems.push(`ui bundle is ${bytes.total} B, over the ${budget.total} B budget`)

  if (input.build === undefined) {
    problems.push(`${UI_EVIDENCE_FILE} is missing; run \`bun run build:ui\` before release:check`)
    return problems
  }
  if (!isRecord(input.build)) {
    problems.push(`${UI_EVIDENCE_FILE} is not a JSON object`)
    return problems
  }
  const build = input.build
  if (typeof build.version !== "string" || build.version === "") problems.push(`${UI_EVIDENCE_FILE} has no version`)
  else if (build.version !== input.expectedVersion) problems.push(`${UI_EVIDENCE_FILE} version ${build.version} differs from the release version ${input.expectedVersion}`)
  if (!Number.isInteger(build.totalBytes) || (build.totalBytes as number) < 0) problems.push(`${UI_EVIDENCE_FILE} has no totalBytes`)
  if (!Array.isArray(build.files)) {
    problems.push(`${UI_EVIDENCE_FILE} has no files list`)
    return problems
  }
  const listed = new Set<string>()
  let listedBytes = 0
  for (const entry of build.files) {
    if (!isUiFile(entry)) {
      problems.push(`${UI_EVIDENCE_FILE} has an invalid files entry: ${JSON.stringify(entry)}`)
      continue
    }
    if (listed.has(entry.path)) problems.push(`${UI_EVIDENCE_FILE} lists ${entry.path} twice`)
    listed.add(entry.path)
    listedBytes += entry.bytes
    if (!measured.has(entry.path)) problems.push(`${UI_EVIDENCE_FILE} lists ${entry.path}, which is not on disk`)
    else if (measured.get(entry.path) !== entry.bytes) problems.push(`${UI_EVIDENCE_FILE} says ${entry.path} is ${entry.bytes} B, measured ${measured.get(entry.path)} B`)
  }
  for (const file of measured.keys()) if (!listed.has(file)) problems.push(`ui-dist contains ${file}, which ${UI_EVIDENCE_FILE} does not list`)
  if (Number.isInteger(build.totalBytes) && build.totalBytes !== listedBytes) problems.push(`${UI_EVIDENCE_FILE} totalBytes ${String(build.totalBytes)} differs from its files sum ${listedBytes}`)
  return problems
}

/** The measured files under a ui-dist directory (recursive, sorted, POSIX separators). */
export function uiDirFiles(dir: string, base = dir): UiFile[] {
  if (!existsSync(dir)) return []
  return readdirSync(dir, { withFileTypes: true })
    .flatMap((entry): UiFile[] => {
      const full = path.join(dir, entry.name)
      const rel = path.relative(base, full).split(path.sep).join("/")
      if (entry.isSymbolicLink()) return [{ path: rel, bytes: 0, symlink: true }]
      if (entry.isDirectory()) return uiDirFiles(full, base)
      if (!entry.isFile()) return []
      return [{ path: rel, bytes: readFileSync(full).length }]
    })
    .sort((a, b) => a.path.localeCompare(b.path))
}

/** Reads and validates a ui-dist directory; undefined evidence stays a problem, never a throw. */
export function uiDirProblems(dir: string, expectedVersion: string, budget: UiBudget = UI_BUDGET): string[] {
  const files = uiDirFiles(dir)
  const evidence = path.join(dir, UI_EVIDENCE_FILE)
  let build: unknown
  if (existsSync(evidence)) {
    try {
      build = JSON.parse(readFileSync(evidence, "utf8"))
    } catch (error) {
      return [`${UI_EVIDENCE_FILE} is not valid JSON: ${(error as Error).message}`]
    }
  }
  const index = path.join(dir, "index.html")
  return uiProblems({ files, build, indexHtml: existsSync(index) ? readFileSync(index, "utf8") : null, expectedVersion, budget })
}
