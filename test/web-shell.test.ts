// Static and built-bundle checks for the functional Rowser web app (web/ -> web-dist/).
import { afterAll, describe, expect, test } from "bun:test"
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs"
import os from "node:os"
import path from "node:path"
import { WEB_ALLOWED_EXTENSIONS, WEB_BUDGET, webBytes, webCategory, webDirFiles, webDirProblems, webProblems } from "../scripts/web-budget"

const repoRoot = path.resolve(import.meta.dir, "..")
const webRoot = path.join(repoRoot, "web")
const distRoot = path.join(repoRoot, "web-dist")

const readText = (file: string) => readFileSync(file, "utf8")

function walk(dir: string, filter: (file: string) => boolean): string[] {
  if (!existsSync(dir)) return []
  return readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const full = path.join(dir, entry.name)
    if (entry.isDirectory()) return walk(full, filter)
    return filter(full) ? [full] : []
  })
}

const html = readText(path.join(webRoot, "index.html"))
const srcFiles = walk(path.join(webRoot, "src"), (file) => file.endsWith(".ts")).sort()
const cssFiles = walk(path.join(webRoot, "styles"), (file) => file.endsWith(".css")).sort()
const allSource = [html, ...srcFiles.map(readText), ...cssFiles.map(readText)].join("\n")
const srcText = srcFiles.map(readText).join("\n")
const cssText = cssFiles.map(readText).join("\n")

const tempDirs: string[] = []
afterAll(() => {
  for (const dir of tempDirs) rmSync(dir, { recursive: true, force: true })
})

const attrValues = (document: string, name: string) =>
  [...document.matchAll(new RegExp(`\\s${name}\\s*=\\s*(?:"([^"]*)"|'([^']*)'|([^\\s>]+))`, "gi"))].map(
    (match) => match[1] ?? match[2] ?? match[3] ?? "",
  )

const FORBIDDEN_COPY: RegExp[] = [
  /static preview/i,
  /\bpilot\b/i,
  /\bRaptor\b/i,
  /\bQ2\b/,
  /\bOP-5\b/,
  /\bC13\b/,
  /EXAMPLE ONLY/i,
  /not a general release/i,
  /\bbearer\b/i,
  /operator gate/i,
  /§12-6/,
  /\bM3\b/,
  /agent mode/i,
  /Pilot 0\.0\.1/i,
  /\boperator\b/i,
]

function assertSafeCopy(text: string, label: string): void {
  for (const pattern of FORBIDDEN_COPY) {
    expect(pattern.test(text), `${label} matches forbidden copy ${pattern}`).toBe(false)
  }
}

describe("web source markup", () => {
  test("document head, landmarks and skip link", () => {
    expect(html.startsWith("<!doctype html>")).toBe(true)
    expect(html).toMatch(/<html lang="pt-BR">/)
    expect(html).toContain('<meta charset="utf-8">')
    expect(html).toContain('name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover"')
    expect(html).toContain("<title>Rowser</title>")
    const body = html.slice(html.indexOf("<body>") + "<body>".length)
    expect(body.trimStart()).toMatch(/^<a class="skip-link" href="#main">Pular para o conteúdo<\/a>/)
    expect(html.indexOf("<header")).toBeLessThan(html.indexOf("<main id=\"main\""))
    expect(html).toContain('<main id="main" tabindex="-1">')
    expect(html).not.toContain("<footer")
    expect(html).not.toMatch(/bottom-nav|bottom_new|tabbar/i)
  })

  test("exactly two primary screens; chat is default and handoff is hidden", () => {
    expect(html).toMatch(/<section id="chat-view" aria-labelledby="chat-title">/)
    expect(html).toMatch(/<section id="handoff-view" aria-labelledby="handoff-title" hidden>/)
    expect(html.indexOf('<section id="chat-view"')).toBeLessThan(html.indexOf('<section id="handoff-view"'))
    expect(html).toContain("Pesquisar ou automatizar na web")
    expect(html).toContain('<h1 id="handoff-title" tabindex="-1">Handoff</h1>')
    expect(html).toContain('<a class="handoff-link" href="#/handoff" id="handoff-link">')
    expect(html).toMatch(/id="handoff-badge" hidden/)
    expect(html).not.toMatch(/href="#handoff" aria-current/)
  })

  test("composer, labels, parallelism and suggestions are labelled", () => {
    expect(html).toContain('<form class="composer" id="composer" novalidate>')
    expect(html).toMatch(/<label class="sr-only" for="goal">Objetivo da pesquisa<\/label>/)
    expect(html).toMatch(/<textarea id="goal" name="goal" rows="1" maxlength="2000"/)
    expect(html).toMatch(/<label class="sr-only" for="parallelism">Número de agentes<\/label>/)
    for (const value of ["auto", "3", "5", "10"]) expect(html).toContain(`value="${value}"`)
    expect(html).toMatch(/<button class="btn btn-primary" id="send" type="submit">Pesquisar<\/button>/)
    expect(html).toContain('<div class="suggestions" id="suggestions" role="group" aria-label="Sugestões"></div>')
    expect(html).toMatch(/<section class="recents" id="recents" aria-labelledby="recents-title" hidden>/)
    expect(html).toContain('<ol class="thread" id="thread" aria-label="Conversa"></ol>')
  })

  test("native dialogs for profile, key and vault", () => {
    for (const id of ["profile-dialog", "key-dialog", "vault-dialog"]) {
      expect(html).toMatch(new RegExp(`<dialog id="${id}"[^>]*>`))
    }
    expect(html).not.toMatch(/<dialog[^>]*\sopen\b/)
    expect(html).toContain('id="profile-dialog" aria-labelledby="profile-title"')
    expect(html).toContain('id="key-dialog" aria-labelledby="key-title" aria-describedby="key-desc"')
    expect(html).toContain('id="vault-dialog" aria-labelledby="vault-title" aria-describedby="vault-desc"')
    expect(html).toMatch(/<input class="field-input" id="api-key" name="api_key" type="password" autocomplete="off" spellcheck="false" maxlength="512"/)
    expect(html).not.toMatch(/type="text"[^>]*id="api-key"|reveal|mostrar senha/i)
    expect(html).toContain("A chave fica salva no servidor e nunca é exibida de novo.")
    expect(html).toContain('name="theme" value="system"')
    expect(html).toContain('name="theme" value="light"')
    expect(html).toContain('name="theme" value="dark"')
  })

  test("every button has type and every form control has a label for", () => {
    const buttons = html.match(/<button\b[^>]*>/g) ?? []
    expect(buttons.length).toBeGreaterThanOrEqual(8)
    for (const button of buttons) expect(button).toMatch(/\stype="(button|submit|reset)"/)
    const controls = [...html.matchAll(/<(input|select|textarea)\b[^>]*>/g)].map((match) => match[0])
    expect(controls.length).toBeGreaterThanOrEqual(6)
    for (const control of controls) {
      const id = /\sid="([^"]+)"/.exec(control)?.[1]
      expect(id, `control without id: ${control}`).toBeDefined()
      expect(html).toMatch(new RegExp(`<label[^>]*\\sfor="${id}"`))
    }
  })

  test("no inline code, external references or missing alt text", () => {
    for (const match of html.matchAll(/<script\b[^>]*>/g)) expect(match[0]).toContain("src=")
    expect(html).not.toMatch(/<style\b/i)
    expect(html).not.toMatch(/\sstyle\s*=/i)
    expect(html).not.toMatch(/\son[a-z]+\s*=/i)
    expect(html).not.toMatch(/javascript:/i)
    for (const image of html.match(/<img\b[^>]*>/g) ?? []) expect(image).toMatch(/\salt="/)
    for (const value of [...attrValues(html, "href"), ...attrValues(html, "src")]) {
      expect(value.startsWith("#") || value.startsWith("/") || value.startsWith("./")).toBe(true)
      expect(value).not.toContain("//")
      expect(value).not.toMatch(/^https?:/i)
    }
    expect(html).not.toMatch(/<(iframe|object|embed|progress|meter)\b/i)
  })

  test("one polite status live region and no extra live regions", () => {
    expect(html.match(/role="status"/g) ?? []).toHaveLength(1)
    expect(html.match(/aria-live/g) ?? []).toHaveLength(1)
    expect(html).toMatch(/<div class="sr-only" id="live" role="status" aria-live="polite" aria-atomic="true"><\/div>/)
    expect(html).toContain('<noscript>O Rowser precisa de JavaScript para funcionar.</noscript>')
  })

  test("brand assets use the official marks and a dark tile derivative", () => {
    const assetsDir = path.join(webRoot, "public", "assets")
    const official32 = readFileSync(path.join(repoRoot, "docs/rowser/assets/v1/swarm-icon-32.png"))
    const official16 = readFileSync(path.join(repoRoot, "docs/rowser/assets/v1/swarm-icon-16.png"))
    const current32 = readFileSync(path.join(assetsDir, "swarm-icon-32.png"))
    const current16 = readFileSync(path.join(assetsDir, "swarm-icon-16.png"))
    expect(current32.equals(official32)).toBe(true)
    expect(current16.equals(official16)).toBe(true)
    const dark = readFileSync(path.join(assetsDir, "swarm-tile-dark-32.png"))
    expect(dark.subarray(1, 4).toString("ascii")).toBe("PNG")
    // PNG IHDR: width/height at bytes 16..24 (big-endian u32)
    expect(dark.readUInt32BE(16)).toBe(32)
    expect(dark.readUInt32BE(20)).toBe(32)
    expect(dark.equals(current32)).toBe(false)
    const iconsBytes = [...walk(assetsDir, () => true)].reduce((sum, file) => sum + readFileSync(file).length, 0)
    expect(iconsBytes).toBeLessThanOrEqual(WEB_BUDGET.icons)
    expect(html).toContain('class="mark mark-light" src="/assets/swarm-icon-32.png"')
    expect(html).toContain('class="mark mark-dark" src="/assets/swarm-tile-dark-32.png"')
  })
})

describe("web source copy, CSS and JS safety", () => {
  test("forbidden product copy and fake metrics are absent", () => {
    assertSafeCopy(allSource, "web source")
    const visibleSources = [html, readText(path.join(webRoot, "src", "i18n.ts"))].join("\n")
    expect(visibleSources).not.toMatch(/\d+\s*%/)
    expect(visibleSources).not.toMatch(/\b0\/0\b/)
    expect(visibleSources).not.toMatch(/\bRaptor\b/i)
    expect(visibleSources).not.toMatch(/Q2|OP-5|C13|§12-6/)
  })

  test("CSS has no dashed borders, gradients, fonts, glow or animation loops", () => {
    expect(cssText).not.toMatch(/dashed/i)
    expect(cssText).not.toMatch(/linear-gradient|radial-gradient|conic-gradient/i)
    expect(cssText).not.toMatch(/@font-face/i)
    expect(cssText).not.toMatch(/url\(\s*["']?https?:/i)
    expect(cssText).not.toMatch(/@keyframes/i)
    expect(cssText).not.toMatch(/backdrop-filter|text-shadow/i)
    expect(cssText).toMatch(/@media \(prefers-reduced-motion: reduce\)/)
    expect(cssText).toMatch(/@media \(forced-colors: active\)/)
    expect(cssText).toMatch(/prefers-color-scheme: dark/)
    expect(cssText).toMatch(/:focus-visible/)
    expect(cssText).toMatch(/outline:\s*3px solid var\(--rs-focus\)/)
    expect(cssText).toMatch(/min-height:\s*44px/)
    expect(cssText).toMatch(/100dvh/)
    expect(cssText).toContain("#D9531E")
    expect(cssText).toContain("#B23A0F")
    expect(cssText).toContain("#F08A5D")
    expect(cssText).not.toMatch(/bottom-nav|tabbar/i)
  })

  test("JS uses no raw HTML sinks, dynamic code or external URLs", () => {
    for (const forbidden of [
      /innerHTML/,
      /outerHTML/,
      /insertAdjacentHTML/,
      /\bdocument\.write\b/,
      /\beval\s*\(/,
      /\bnew Function\b/,
      /Authorization/i,
      /\bBearer\b/i,
      /\brstr1\b/,
      /\bjti\b/,
      /sessionStorage/,
      /indexedDB/,
      /document\.cookie/,
      /https?:\/\//,
    ]) {
      expect(srcText, `source contains ${forbidden}`).not.toMatch(forbidden)
    }
    expect(srcText).not.toMatch(/\bfetch\s*\(\s*["']https?:/)
  })

  test("localStorage uses only the theme and parallelism allowlist with guards", () => {
    expect(srcText).toContain('THEME_KEY = "rowser.theme"')
    expect(srcText).toContain('PARALLELISM_KEY = "rowser.parallelism"')
    expect(srcText).toContain("STORAGE_ALLOWLIST = [THEME_KEY, PARALLELISM_KEY] as const")
    const literals = [...srcText.matchAll(/(?:getItem|setItem|removeItem)\(\s*["'`]([^"'`]+)["'`]/g)].map((m) => m[1])
    expect(literals).toEqual([])
    const storageKeys = [...srcText.matchAll(/storage\.(?:getItem|setItem)\(\s*["'`]([^"'`]+)["'`]/g)].map((m) => m[1])
    expect(storageKeys).toEqual([])
    expect(srcText).toMatch(/try\s*\{[\s\S]*?localStorage/)
  })

  test("key input is write-only in the source", () => {
    expect(html).toContain('type="password"')
    expect(srcText).not.toMatch(/api_key.*localStorage|localStorage.*api_key/i)
    expect(srcText).toContain("api_key: normalizeApiKey")
    expect(srcText).not.toMatch(/saveKey[\s\S]{0,120}console\./)
  })
})

describe("web budget validator", () => {
  const goodIndex = '<link rel="stylesheet" href="/ui/assets/app-abc12345.css"><script type="module" src="/ui/assets/app-abc12345.js"></script>'
  const files = [
    { path: "index.html", bytes: Buffer.byteLength(goodIndex) },
    { path: "assets/app-abc12345.css", bytes: 1000 },
    { path: "assets/app-abc12345.js", bytes: 2000 },
    { path: "assets/swarm-icon-32.png", bytes: 500 },
  ]

  test("categories and byte sums", () => {
    expect(webCategory("index.html")).toBe("index")
    expect(webCategory("assets/app.css")).toBe("css")
    expect(webCategory("assets/app.js")).toBe("js")
    expect(webCategory("assets/swarm-icon-32.png")).toBe("icons")
    expect(webCategory("assets/x.json")).toBe("other")
    const bytes = webBytes(files)
    expect(bytes.total).toBe(files.reduce((sum, file) => sum + file.bytes, 0))
    expect(WEB_BUDGET.index).toBe(24 * 1024)
    expect(WEB_BUDGET.total).toBe(320 * 1024)
  })

  test("accepts a valid dist and rejects broken fixtures", () => {
    expect(webProblems({ files, indexHtml: goodIndex })).toEqual([])
    expect(webProblems({ files, indexHtml: null })).toContain("web-dist/index.html is missing")
    expect(webProblems({ files: files.filter((f) => f.path !== "assets/app-abc12345.js"), indexHtml: goodIndex })).toContain(
      "index.html references assets/app-abc12345.js, which is not in web-dist",
    )
    expect(webProblems({ files: [...files, { path: "assets/app.js.map", bytes: 10 }], indexHtml: goodIndex }).join(" ")).toContain("source map")
    expect(webProblems({ files: [...files, { path: "assets/font.woff2", bytes: 10 }], indexHtml: goodIndex }).join(" ")).toContain("non-allowlisted extension")
    expect(webProblems({ files: [...files, { path: "assets/extra.js", bytes: 10 }], indexHtml: goodIndex }).join(" ")).toContain("expected one entry bundle")
    expect(webProblems({ files, indexHtml: '<script src="https://evil.example/x.js"></script>' }).join(" ")).toContain("only #fragments")
    expect(webProblems({ files, indexHtml: '<a href="/login?next=/ui/">Entrar</a>' })).toEqual([])
    expect(webProblems({ files, indexHtml: '<a href="/other">x</a>' }).join(" ")).toContain("only #fragments")
    const tiny = { index: 10, css: 10, js: 10, icons: 10, total: 40 }
    expect(webProblems({ files, indexHtml: goodIndex, budget: tiny }).length).toBeGreaterThan(0)
    expect((WEB_ALLOWED_EXTENSIONS as readonly string[]).includes(".html")).toBe(true)
  })

  test("temp dir fixture round-trips through webDirProblems", () => {
    const dir = mkdtempSync(path.join(os.tmpdir(), "web-budget-"))
    tempDirs.push(dir)
    mkdirSync(path.join(dir, "assets"), { recursive: true })
    writeFileSync(path.join(dir, "index.html"), goodIndex)
    writeFileSync(path.join(dir, "assets", "app-abc12345.css"), "a{}")
    writeFileSync(path.join(dir, "assets", "app-abc12345.js"), "console")
    writeFileSync(path.join(dir, "assets", "swarm-icon-32.png"), Buffer.from([1, 2, 3]))
    const list = webDirFiles(dir)
    expect(list.map((file) => file.path)).toEqual([
      "assets/app-abc12345.css",
      "assets/app-abc12345.js",
      "assets/swarm-icon-32.png",
      "index.html",
    ])
    expect(webDirProblems(dir)).toEqual([])
  })
})

describe("built web-dist", () => {
  if (!existsSync(path.join(distRoot, "index.html"))) {
    test.skip("web-dist not built yet", () => {})
  } else {
    const builtHtml = readText(path.join(distRoot, "index.html"))
    const builtCss = walk(path.join(distRoot, "assets"), (file) => file.endsWith(".css")).map(readText).join("\n")
    const builtJs = walk(path.join(distRoot, "assets"), (file) => file.endsWith(".js")).map(readText).join("\n")

    test("passes budget, allowlist and index reference validation", () => {
      expect(webDirProblems(distRoot)).toEqual([])
      const files = webDirFiles(distRoot)
      const categories = webBytes(files)
      expect(categories.index).toBeGreaterThan(0)
      expect(categories.index).toBeLessThanOrEqual(WEB_BUDGET.index)
      expect(categories.css).toBeLessThanOrEqual(WEB_BUDGET.css)
      expect(categories.js).toBeLessThanOrEqual(WEB_BUDGET.js)
      expect(categories.icons).toBeLessThanOrEqual(WEB_BUDGET.icons)
      expect(categories.total).toBeLessThanOrEqual(WEB_BUDGET.total)
    })

    test("index uses hashed /ui/assets bundles and keeps the static shell contract", () => {
      expect(builtHtml).toMatch(/<script type="module" crossorigin src="\/ui\/assets\/index-[A-Za-z0-9_-]+\.js"><\/script>/)
      expect(builtHtml).toMatch(/<link rel="stylesheet" crossorigin href="\/ui\/assets\/index-[A-Za-z0-9_-]+\.css">/)
      expect(builtHtml).not.toMatch(/<style\b/i)
      expect(builtHtml).not.toMatch(/\sstyle\s*=/i)
      expect(builtHtml).not.toMatch(/\son[a-z]+\s*=/i)
      for (const match of builtHtml.matchAll(/<script\b[^>]*>/g)) expect(match[0]).toContain("src=")
      for (const value of [...attrValues(builtHtml, "href"), ...attrValues(builtHtml, "src")]) {
        expect(value.startsWith("#") || value.startsWith("/ui/assets/") || value === "/login?next=/ui/").toBe(true)
      }
      expect(builtHtml).toContain('id="chat-view"')
      expect(builtHtml).toContain('id="handoff-view"')
      expect(builtHtml).toContain('id="profile-dialog"')
      expect(builtHtml).toContain('id="key-dialog"')
      expect(builtHtml).toContain('id="vault-dialog"')
      expect(builtHtml).toContain('id="takeover-banner"')
      expect(builtHtml).toContain('id="running-indicator"')
      expect(builtHtml).toContain('lang="pt-BR"')
      assertSafeCopy(builtHtml, "built index")
    })

    test("built CSS and JS keep the safety and visual rules", () => {
      expect(builtCss).not.toMatch(/dashed|linear-gradient|radial-gradient|@font-face|url\(\s*["']?https?:/i)
      expect(builtCss).not.toMatch(/@keyframes/)
      expect(builtCss).toContain("prefers-reduced-motion")
      expect(builtJs).not.toMatch(/innerHTML|outerHTML|insertAdjacentHTML|\bdocument\.write\b/)
      expect(builtJs).not.toMatch(/\bnew Function\b|\beval\s*\(/)
      expect(builtJs).not.toMatch(/Authorization|\bBearer\b|\brstr1\b/)
      expect(builtJs).not.toMatch(/https?:\/\//)
      assertSafeCopy(builtJs, "built js")
    })
  }
})
