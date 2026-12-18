// P0 static shell hardening: skip-link router behavior, built-index minification and ui-budget
// validator parity with browse-relay/build.rs (hidden paths, pairing case, symlinks). No browser.
import { describe, expect, test } from "bun:test"
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, symlinkSync, writeFileSync } from "node:fs"
import os from "node:os"
import path from "node:path"
import { UI_BUDGET, uiDirProblems, uiProblems } from "../scripts/ui-budget"

const repoRoot = path.resolve(import.meta.dir, "..")
const readText = (file: string) => readFileSync(path.join(repoRoot, file), "utf8")
const html = readText("ui/index.html")
const router = readText("ui/src/main.ts")
const uiDist = path.join(repoRoot, "rust", "crates", "browse-relay", "ui-dist")
const version = (JSON.parse(readText("cli/package.json")) as { version: string }).version

const entry = (file: string, bytes: number) => ({ path: file, bytes })
const goodIndex = '<link rel=stylesheet href=/ui/assets/a-1.css><script src=/ui/assets/a-1.js></script>'
const goodBuild = (files: { path: string; bytes: number }[]) => ({ build: "test", version: "9.9.9", files, totalBytes: files.reduce((sum, file) => sum + file.bytes, 0) })
const fixtureDir = (files: Record<string, string>, index: string) => {
  const dir = mkdtempSync(path.join(os.tmpdir(), "ui-readiness-"))
  mkdirSync(path.join(dir, "assets"), { recursive: true })
  for (const [name, body] of Object.entries(files)) writeFileSync(path.join(dir, name), body)
  writeFileSync(path.join(dir, "index.html"), index)
  const list = Object.entries(files).map(([name, body]) => entry(name, Buffer.byteLength(body))).concat(entry("index.html", Buffer.byteLength(index)))
  writeFileSync(path.join(dir, "ui-build.json"), JSON.stringify(goodBuild(list)))
  return dir
}

describe("skip-link router", () => {
  test("source handles #main before view routing and focuses the main landmark", () => {
    expect(html).toContain('<a href=#main>Skip to content</a>')
    expect(html).toMatch(/<main id=main tabindex=-1 aria-label="Rowser static preview">/)
    const branch = /if \(id === "main"\) \{([\s\S]*?)\n  \}/.exec(router)?.[1] ?? ""
    expect(branch).toContain('document.getElementById("main")?.focus({ preventScroll: true })')
    expect(branch).toContain("return")
    expect(branch).not.toContain("handoff")
    expect(branch).not.toContain("-title")
    expect(router.indexOf('if (id === "main")')).toBeLessThan(router.indexOf('const active: View = isView(id) ? id : "handoff"'))
    expect(router).toContain('addEventListener("hashchange", () => render(true))')
    expect(router).toContain("render(false)")
    expect(router).not.toMatch(/(?:pushState|replaceState|location\.hash\s*=|location\.assign|location\.replace)/)
    for (const forbidden of ["fetch", "XMLHttpRequest", "WebSocket", "localStorage", "sessionStorage", "indexedDB", "serviceWorker", "document.cookie", "innerHTML", "setTimeout"])
      expect(router).not.toContain(forbidden)
  })

  if (existsSync(path.join(uiDist, "index.html"))) {
    const builtJs = readFileSync(path.join(uiDist, "ui-build.json"), "utf8")
    const files = (JSON.parse(builtJs) as { files: { path: string }[] }).files
    const jsFile = files.find((file) => file.path.endsWith(".js"))?.path
    const js = jsFile ? readFileSync(path.join(uiDist, jsFile), "utf8") : ""

    const boot = (initialHash: string) => {
      const state = { hash: initialHash }
      const focusable = (id: string) => {
        const calls: unknown[] = []
        return { id, calls, focus(options: unknown) { calls.push(options) } }
      }
      const views = ["handoff", "hunts", "vault", "settings"]
      const elements = new Map<string, ReturnType<typeof focusable> & { hidden: boolean }>()
      for (const view of views) {
        elements.set(view, { ...focusable(view), hidden: view !== "handoff" })
        elements.set(`${view}-title`, { ...focusable(`${view}-title`), hidden: false })
      }
      const main = { ...focusable("main"), hidden: false }
      elements.set("main", main)
      const links = new Map(
        views.map((view) => {
          const attrs = new Map<string, string>(view === "handoff" ? [["aria-current", "page"]] : [])
          return [
            view,
            {
              attrs,
              setAttribute(name: string, value: string) {
                attrs.set(name, value)
              },
              removeAttribute(name: string) {
                attrs.delete(name)
              },
            },
          ] as const
        }),
      )
      const document = {
        getElementById: (id: string) => elements.get(id) ?? null,
        querySelector: (selector: string) => links.get(/nav a\[href="#([^"]+)"\]/.exec(selector)?.[1] ?? "") ?? null,
      }
      const listeners: { hashchange?: () => void } = {}
      const addEventListener = (type: "hashchange", handler: () => void) => {
        listeners[type] = handler
      }
      new Function("location", "document", "addEventListener", js)(state, document, addEventListener)
      const fire = (hash: string) => {
        state.hash = hash
        listeners.hashchange?.()
      }
      return { elements, links, main, fire }
    }

    test("built router keeps the current view on #main and focuses main without moving to Handoff", () => {
      expect(js.length).toBeGreaterThan(0)
      const dom = boot("#handoff")
      dom.fire("#settings")
      expect(dom.elements.get("settings")!.hidden).toBe(false)
      expect(dom.links.get("settings")!.attrs.get("aria-current")).toBe("page")
      expect(dom.elements.get("settings-title")!.calls).toEqual([{ preventScroll: true }])
      dom.fire("#main")
      expect(dom.main.calls).toEqual([{ preventScroll: true }])
      expect(dom.elements.get("main")!.calls).toEqual([{ preventScroll: true }])
      expect(dom.elements.get("handoff-title")!.calls).toEqual([])
      expect(dom.elements.get("settings")!.hidden).toBe(false)
      expect(dom.elements.get("handoff")!.hidden).toBe(true)
      expect(dom.elements.get("hunts")!.hidden).toBe(true)
      expect(dom.links.get("settings")!.attrs.get("aria-current")).toBe("page")
      expect(dom.links.get("handoff")!.attrs.get("aria-current")).toBeUndefined()
    })

    test("built router handles an initial #main hash and unknown hashes safely", () => {
      const initial = boot("#main")
      expect(initial.main.calls).toEqual([])
      expect(initial.elements.get("handoff")!.hidden).toBe(false)
      expect(initial.elements.get("settings")!.hidden).toBe(true)
      expect(initial.links.get("handoff")!.attrs.get("aria-current")).toBe("page")
      initial.fire("#unknown")
      expect(initial.elements.get("handoff")!.hidden).toBe(false)
      expect(initial.elements.get("settings")!.hidden).toBe(true)
      expect(initial.elements.get("handoff-title")!.calls).toEqual([{ preventScroll: true }])
    })
  }
})

describe("product shell accessibility and responsive structure", () => {
  const css = readText("ui/src/tokens.css") + "\n" + readText("ui/src/shell.css")

  test("landmarks stay in reading order with the skip link first", () => {
    const body = html.slice(html.indexOf("<body>") + "<body>".length)
    expect(body.trimStart()).toMatch(/^<a href=#main>Skip to content<\/a>/)
    expect(html.indexOf("<header>")).toBeLessThan(html.indexOf("<main id=main"))
    expect(html.indexOf("<main id=main")).toBeLessThan(html.indexOf("<footer>"))
    expect(html).toMatch(/<header>[\s\S]*<nav aria-label=Primary>[\s\S]*<\/nav>[\s\S]*<\/header>/)
    expect(html).toMatch(/<div role=status aria-live=polite aria-atomic=true class=sr-only><\/div>/)
    for (const view of ["handoff", "hunts", "vault", "settings"]) {
      expect(html).toMatch(new RegExp(`<section id=${view} aria-labelledby=${view}-title`))
    }
  })

  test("native disclosure and static disabled controls stay keyboard-safe", () => {
    const details = html.match(/<details>/g) ?? []
    expect(details.length).toBeGreaterThanOrEqual(5)
    expect(html.match(/<summary>/g) ?? []).toHaveLength(details.length)
    expect(html).not.toMatch(/<details[^>]*\sopen/)
    expect(css).toMatch(/:focus-visible\s*\{[^}]*outline:\s*3px solid var\(--rs-accent-text\);[^}]*outline-offset:\s*2px;/)
    expect(css).toMatch(/summary\s*\{[^}]*min-height:\s*var\(--rs-target-min\)/)
    expect(css).toMatch(/@media \(prefers-reduced-motion: reduce\)/)
    expect(css).toMatch(/@media \(prefers-color-scheme: dark\)/)
    expect(css).toContain("color-scheme: light dark")
    for (const button of html.match(/<button\b[^>]*>/g) ?? []) {
      expect(button).toContain("disabled")
      expect(button).toContain("aria-disabled=true")
      expect(button).toMatch(/aria-describedby=[\w-]+/)
    }
  })

  test("mobile layout uses fixed bottom navigation, safe area and fluid columns", () => {
    expect(css).toMatch(/@media \(max-width: 720px\)/)
    expect(css).toMatch(/header nav\s*\{[^}]*position:\s*fixed;[^}]*inset:\s*auto 0 0;/)
    expect(css).toMatch(/grid-template-columns:\s*repeat\(4, minmax\(0, 1fr\)\)/)
    expect(css).toContain("padding-bottom: calc(72px + env(safe-area-inset-bottom))")
    expect(css).toContain("padding-bottom: env(safe-area-inset-bottom)")
    expect(css).toMatch(/header nav a\s*\{[^}]*min-width:\s*0/)
    expect(css).toMatch(/header nav a\s*\{[^}]*min-height:\s*56px/)
    expect(css).not.toMatch(/overflow-x:\s*(?:hidden|scroll)/)
  })
})

describe("ui-budget parity with build.rs", () => {
  const base = [entry("index.html", goodIndex.length), entry("assets/a-1.css", 10), entry("assets/a-1.js", 20)]

  test("hidden paths fail", () => {
    const files = [...base, entry("assets/.hidden.js", 1)]
    const problems = uiProblems({ files, build: goodBuild(base), indexHtml: goodIndex, expectedVersion: "9.9.9" }).join("\n")
    expect(problems).toContain("hidden path")
  })

  test("relay-pairing.json fails case-insensitively", () => {
    const files = [...base, entry("assets/Relay-Pairing.JSON", 2)]
    const problems = uiProblems({ files, build: goodBuild(base), indexHtml: goodIndex, expectedVersion: "9.9.9" }).join("\n")
    expect(problems.toLowerCase()).toContain("relay-pairing.json")
  })

  test("a symlink in ui-dist fails closed", () => {
    const dir = fixtureDir({ "assets/a-1.css": "c".repeat(10), "assets/a-1.js": "j".repeat(20) }, goodIndex)
    const outside = mkdtempSync(path.join(os.tmpdir(), "ui-readiness-outside-"))
    try {
      writeFileSync(path.join(outside, "external.js"), "external")
      symlinkSync(path.join(outside, "external.js"), path.join(dir, "assets", "link.js"))
      const problems = uiDirProblems(dir, "9.9.9").join("\n")
      expect(problems).toContain("symlink")
    } finally {
      rmSync(dir, { recursive: true, force: true })
      rmSync(outside, { recursive: true, force: true })
    }
  })

  test("budget ceilings stay unchanged", () => {
    expect(UI_BUDGET).toEqual({ index: 8 * 1024, css: 32 * 1024, js: 200 * 1024, icons: 16 * 1024, total: 256 * 1024 })
  })
})

if (existsSync(path.join(uiDist, "index.html"))) {
  test("built index is collapsed and evidence bytes match the minified file", () => {
    const distIndex = readFileSync(path.join(uiDist, "index.html"), "utf8")
    const build = JSON.parse(readFileSync(path.join(uiDist, "ui-build.json"), "utf8")) as { files: { path: string; bytes: number }[]; totalBytes: number }
    expect(distIndex).not.toMatch(/>\s+</)
    expect(distIndex).not.toContain("\n")
    expect(distIndex.trim()).toBe(distIndex)
    const listed = build.files.find((file) => file.path === "index.html")
    expect(listed?.bytes).toBe(Buffer.byteLength(distIndex, "utf8"))
    expect(uiDirProblems(uiDist, version)).toEqual([])
    expect(distIndex).toContain("What are we running after today?")
    expect(distIndex).toContain("<summary>Known limits</summary>")
    expect(distIndex).not.toMatch(/<(form|input|textarea|select|iframe|object|embed|progress|meter)\b/i)
  })
}
