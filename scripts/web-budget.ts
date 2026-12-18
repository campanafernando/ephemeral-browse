// Functional Rowser web app bundle budget and web-dist validator. The relay shell budget in
// scripts/ui-budget.ts is separate and unchanged.
import { existsSync, readFileSync, readdirSync } from "node:fs"
import path from "node:path"

/** Raw-byte ceilings for web-dist (web/ built to be served by the bridge at /ui/). */
export const WEB_BUDGET = {
  index: 24 * 1024,
  css: 48 * 1024,
  js: 200 * 1024,
  icons: 16 * 1024,
  total: 320 * 1024,
} as const

export type WebBudget = typeof WEB_BUDGET
export type WebCategory = "index" | "css" | "js" | "icons" | "other"
export type WebFile = { path: string; bytes: number; symlink?: boolean }

/** Extensions accepted by the bridge static allowlist. */
export const WEB_ALLOWED_EXTENSIONS = [".html", ".js", ".css", ".png", ".svg", ".json", ".webmanifest"] as const

export function webCategory(file: string): WebCategory {
  const ext = path.extname(file).toLowerCase()
  if (file === "index.html") return "index"
  if (ext === ".css") return "css"
  if (ext === ".js") return "js"
  if (ext === ".png" || ext === ".svg") return "icons"
  return "other"
}

export function webBytes(files: WebFile[]): Record<WebCategory | "total", number> {
  const sums: Record<WebCategory | "total", number> = { index: 0, css: 0, js: 0, icons: 0, other: 0, total: 0 }
  for (const file of files) {
    const category = webCategory(file.path)
    sums[category] += file.bytes
    sums.total += file.bytes
  }
  return sums
}

const isSafeRelative = (file: string) => !path.isAbsolute(file) && !file.split("/").includes("..") && !file.includes("\\")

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
    if (value === "/login?next=/ui/") continue
    problems.push(`index.html references ${JSON.stringify(value)}; only #fragments, /ui/assets/ and /login?next=/ui/ are allowed`)
  }
  return { assets, problems }
}

export function webProblems(input: { files: WebFile[]; indexHtml: string | null; budget?: WebBudget }): string[] {
  const problems: string[] = []
  const budget = input.budget ?? WEB_BUDGET
  const measured = new Map(input.files.map((file) => [file.path, file.bytes]))

  for (const file of input.files) {
    if (!isSafeRelative(file.path)) problems.push(`web-dist file path is not a safe relative path: ${JSON.stringify(file.path)}`)
    if (file.path.split("/").some((part) => part.startsWith("."))) problems.push(`web-dist contains a hidden path: ${file.path}`)
    if (file.symlink) problems.push(`web-dist contains a symlink: ${file.path}`)
    const ext = path.extname(file.path).toLowerCase()
    if (ext === ".map") problems.push(`web-dist contains a source map: ${file.path}`)
    if (!(WEB_ALLOWED_EXTENSIONS as readonly string[]).includes(ext)) problems.push(`web-dist file has a non-allowlisted extension: ${file.path}`)
  }

  if (!measured.has("index.html") || input.indexHtml === null) {
    problems.push("web-dist/index.html is missing")
  } else if (input.indexHtml.trim() === "") {
    problems.push("web-dist/index.html is empty")
  } else {
    if (/data-ui-fallback\s*=\s*["']?1/.test(input.indexHtml)) problems.push("index.html is the fallback placeholder")
    const refs = indexReferences(input.indexHtml)
    problems.push(...refs.problems)
    for (const asset of refs.assets) {
      if (!measured.has(asset)) problems.push(`index.html references ${asset}, which is not in web-dist`)
    }
  }

  const jsFiles = input.files.filter((file) => file.path.endsWith(".js"))
  const cssFiles = input.files.filter((file) => file.path.endsWith(".css"))
  if (jsFiles.length === 0) problems.push("web-dist has no JavaScript bundle")
  if (jsFiles.length > 1) problems.push(`web-dist has ${jsFiles.length} JS files; expected one entry bundle`)
  if (cssFiles.length === 0) problems.push("web-dist has no CSS bundle")
  if (cssFiles.length > 1) problems.push(`web-dist has ${cssFiles.length} CSS files; expected one stylesheet`)

  const bytes = webBytes(input.files)
  for (const category of ["index", "css", "js", "icons"] as const) {
    if (bytes[category] > budget[category]) problems.push(`${category} is ${bytes[category]} B, over the ${budget[category]} B budget`)
  }
  if (bytes.total > budget.total) problems.push(`web bundle is ${bytes.total} B, over the ${budget.total} B budget`)
  return problems
}

export function webDirFiles(dir: string, base = dir): WebFile[] {
  if (!existsSync(dir)) return []
  return readdirSync(dir, { withFileTypes: true })
    .flatMap((entry): WebFile[] => {
      const full = path.join(dir, entry.name)
      const rel = path.relative(base, full).split(path.sep).join("/")
      if (entry.isSymbolicLink()) return [{ path: rel, bytes: 0, symlink: true }]
      if (entry.isDirectory()) return webDirFiles(full, base)
      if (!entry.isFile()) return []
      return [{ path: rel, bytes: readFileSync(full).length }]
    })
    .sort((a, b) => a.path.localeCompare(b.path))
}

export function webDirProblems(dir: string, budget: WebBudget = WEB_BUDGET): string[] {
  const files = webDirFiles(dir)
  const index = path.join(dir, "index.html")
  return webProblems({ files, indexHtml: existsSync(index) ? readFileSync(index, "utf8") : null, budget })
}
