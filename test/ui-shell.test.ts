// Static checks for the P0 shell (no Chrome): ui/ source always, built ui-dist when present, and the
// ui-budget validator with temp fixtures. Copy/asset rules: f12-w0-spec §4.2/§6.1, f12-w0-a11y §3.
import { afterAll, describe, expect, test } from "bun:test"
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs"
import os from "node:os"
import path from "node:path"
import { UI_ALLOWED_EXTENSIONS, UI_BUDGET, uiBytes, uiDirFiles, uiDirProblems, uiProblems } from "../scripts/ui-budget"

const repoRoot = path.resolve(import.meta.dir, "..")
const uiDist = path.join(repoRoot, "rust", "crates", "browse-relay", "ui-dist")
const readText = (file: string) => readFileSync(path.join(repoRoot, file), "utf8")
const readBytes = (file: string) => readFileSync(path.join(repoRoot, file))

const html = readText("ui/index.html")
const router = readText("ui/src/main.ts")
const css = readText("ui/src/tokens.css") + "\n" + readText("ui/src/shell.css")
const version = (JSON.parse(readText("cli/package.json")) as { version: string }).version

const tempDirs: string[] = []
afterAll(() => {
  for (const dir of tempDirs) rmSync(dir, { recursive: true, force: true })
})

/** Visible text of an HTML document: tags dropped, whitespace collapsed. */
const textOf = (document: string) =>
  document
    .replace(/<[^>]*>/g, " ")
    .replace(/\s+/g, " ")
    .trim()

const text = textOf(html)

const attributes = (document: string, name: string) =>
  [...document.matchAll(new RegExp(`\\s${name}\\s*=\\s*(?:"([^"]*)"|'([^']*)'|([^\\s>]+))`, "gi"))].map((match) => match[1] ?? match[2] ?? match[3] ?? "")

const timerLike = /\b\d+\s*(?:min|s|ms)\b/

describe("ui shell markup", () => {
  test("document head and landmarks", () => {
    expect(html.startsWith("<!doctype html>")).toBe(true)
    expect(html).toMatch(/<html lang=["']?en["']?>/)
    expect(html).toContain("<meta charset=utf-8>")
    expect(html).toMatch(/<meta name=viewport content="width=device-width, initial-scale=1">/)
    expect(html).toContain("<title>Rowser — static preview shell (pilot 0.0.1)</title>")
    expect(html).not.toContain("<base")
    expect(html).toMatch(/<header>/)
    expect(html).toMatch(/<header>[\s\S]*<a href=#handoff><img src=\.\/assets\/swarm-icon-32\.png alt="">rowser<\/a>/)
    expect(html).toMatch(/<nav aria-label=Primary>/)
    expect(html).toMatch(/<main id=main tabindex=-1 aria-label="Rowser static preview">/)
    expect(html).not.toMatch(/<main[^>]*aria-labelledby/)
    expect(html).toMatch(/<footer>/)
  })

  test("skip link is first and targets main", () => {
    const afterBody = html.slice(html.indexOf("<body>") + "<body>".length)
    expect(afterBody.trimStart()).toMatch(/^<a[^>]*href=#main>Skip to content<\/a>/)
    expect(css).toMatch(/a\[href="#main"\][^{]*\{[^}]*top:\s*-64px/)
    expect(css).toMatch(/a\[href="#main"\]:focus[^{]*\{[^}]*top:\s*var\(--rs-space-2\)/)
  })

  test("four hash destinations, four matching sections, Handoff default", () => {
    const nav = /<nav[^>]*>([\s\S]*?)<\/nav>/.exec(html)?.[1] ?? ""
    expect([...nav.matchAll(/<a href=#(handoff|hunts|vault|settings)[^>]*>/g)].map((match) => match[1])).toEqual(["handoff", "hunts", "vault", "settings"])
    for (const view of ["handoff", "hunts", "vault", "settings"]) {
      expect(html).toContain(`<section id=${view} aria-labelledby=${view}-title`)
      expect(html).toContain(`<h1 id=${view}-title tabindex=-1>`)
    }
    expect(html).toMatch(/<a href=#handoff aria-current=page>/)
    expect(html.indexOf("<section id=handoff")).toBeLessThan(html.indexOf("<section id=hunts"))
    // Pre-JS: only Handoff is visible; the router reveals the others.
    expect(html).toMatch(/<section id=handoff [^>]*>/)
    for (const view of ["hunts", "vault", "settings"]) expect(html).toMatch(new RegExp(`<section id=${view} [^>]*hidden>`))
    expect(html).not.toMatch(/<a href="#">/)
  })

  test("one empty status region, no alerts or extra live regions", () => {
    const status = html.match(/<div role=status aria-live=polite aria-atomic=true class=sr-only><\/div>/g) ?? []
    expect(status).toHaveLength(1)
    const rest = html.replace(status[0]!, "")
    expect(rest).not.toMatch(/role=alert/)
    expect(rest).not.toMatch(/aria-live/)
    expect(html.match(/aria-live/g) ?? []).toHaveLength(1)
    expect(html.match(/role=(status|alert)/g) ?? []).toEqual(["role=status"])
    expect(css).toMatch(/\.sr-only\s*\{[^}]*clip:\s*rect\(0 0 0 0\)/)
    expect(css).not.toMatch(/\.sr-only\s*\{[^}]*display:\s*none/)
  })

  test("no inline code, embeds or event handlers", () => {
    for (const match of html.matchAll(/<script\b[^>]*>/g)) expect(match[0]).toContain("src=")
    expect(html).not.toMatch(/<style\b/i)
    expect(html).not.toMatch(/\sstyle\s*=/i)
    expect(html).not.toMatch(/\son[a-z]+\s*=/i)
    expect(html).not.toMatch(/javascript:/i)
    expect(html).not.toMatch(/data:/i)
    for (const tag of ["form", "input", "textarea", "select", "iframe", "object", "embed", "progress", "meter"]) expect(html.toLowerCase()).not.toContain(`<${tag}`)
  })

  test("preview controls are disabled with a described reason", () => {
    const buttons = html.match(/<button\b[^>]*>/g) ?? []
    expect(buttons.length).toBeGreaterThanOrEqual(6)
    for (const button of buttons) {
      expect(button).toContain("type=button")
      expect(button).toContain("disabled")
      expect(button).toContain("aria-disabled=true")
      const describedBy = /aria-describedby=([\w-]+)/.exec(button)?.[1]
      expect(describedBy).toBeDefined()
      const note = new RegExp(`id=${describedBy}>([^<]+)<`).exec(html)?.[1]
      expect(note && note.length > 10).toBe(true)
    }
    expect(html.match(/<button\b/g) ?? []).toHaveLength(buttons.length)
    expect(html).not.toMatch(/<button(?![^>]*disabled)/)
  })

  test("status dots are decorative and always paired with text", () => {
    const dots = html.match(/<span class=[wo] aria-hidden=true><\/span>/g) ?? []
    expect(dots.length).toBeGreaterThanOrEqual(2)
    expect(html.match(/aria-hidden=true/g)?.length).toBe(dots.length)
    expect(html).toMatch(/aria-hidden=true><\/span><strong>Example Hunt · pricing sweep<\/strong>/)
    expect(html).toMatch(/Paused — needs you/)
    expect(html).toMatch(/Running/)
  })

  test("every image has alt and every local reference is a fragment or copied asset", () => {
    for (const image of html.match(/<img\b[^>]*>/g) ?? []) expect(image).toMatch(/\salt(?:=|\s)/)
    for (const value of [...attributes(html, "href"), ...attributes(html, "src")]) {
      expect(value.startsWith("#") || value.startsWith("./")).toBe(true)
      expect(value).not.toContain("//")
      expect(value).not.toContain("http")
    }
    expect(html).toContain('href=./assets/swarm-icon-16.png')
    expect(html).toContain('href=./assets/swarm-icon-32.png')
  })
})

describe("ui shell copy", () => {
  const required = [
    "Pilot 0.0.1 · in evolution · not a general release",
    "Skip to content",
    "Static preview shell",
    "Static preview shell — no live data, no actions, and no bearer token in this page. Data access is an open operator gate (Q2/OP-5).",
    "Nothing waiting for you.",
    "Live handoff data is not connected in this static shell.",
    "Example only — static, not live",
    "Preview — 2FA approval card (static example)",
    "2FA approval",
    "Two-step confirmation",
    "origin: https://example.com",
    "This Raptor is paused at sign-in; sibling Raptors continue.",
    "Expiry: server metadata when live; absent here.",
    "Parked — human handoff",
    "OTP auto-fill parked; real mailbox is human handoff.",
    "TOTP fill via vault_totp is separate.",
    "Blind fill result: [hidden: N characters]",
    "Only the count is shown; never a value, seed, code or token.",
    "capture paused — password visible",
    "B10 pauses capture while a password is visible",
    "it is not pixel redaction",
    "Re-mask to resume capture.",
    "Approve one-time code fill",
    "Decline",
    "Actions are disabled in the pilot 0.0.1 static shell. Approving authorizes one single-use server-side fill; it never reveals a value.",
    "No live Hunts are shown in this static shell.",
    "Preview — Hunt rows (static example)",
    "Example Hunt · pricing sweep",
    "One Raptor needs you; others continue.",
    "Paused — needs you",
    "Example Hunt · account setup",
    "Metadata only.",
    "Running",
    "Keep packs small on shared hosts. Resolve a paused Raptor in Handoff.",
    "+ New Hunt",
    "New Hunt is not available in pilot 0.0.1 static shell.",
    "References only; values stay in the relay and are never shown here. No live Vault data in this static shell.",
    "Preview — masked references (static example)",
    "vault://browser/example/totp",
    "vault://browser/example/login",
    "vault://browser/example/card",
    "vault://browser/example/otp",
    "Needs replacement",
    "Only fictional vault://browser/example/* refs are shown.",
    "no reveal or copy control",
    "is a proposed label (OP-8)",
    "+ Add reference",
    "Verify",
    "Replace reference",
    "Vault actions are not wired in pilot 0.0.1 static shell.",
    "Never paste or display a secret value.",
    "Rowser pilot 0.0.1 — in evolution, under operator validation. Not a general release.",
    "No live data, actions, bearer token, storage, cookies or service worker.",
    "Capability enforcement: default OFF.",
    "resets on restart",
    "OPENCODE_BROWSER_LEASE_ENFORCE",
    "absent telemetry stays unknown.",
    "This UI shell is loopback-only; remote UI access and mobile install are not shipped (C13 open).",
    "No embedded content engine; that phase remains open, not promised.",
    "No CAPTCHA solver; a human resolves challenges.",
    "UI/UX-03",
    "C13",
    "Q2/OP-5",
    "OP-6",
    "OP-13",
    "§12-6",
    "M3",
    "Mode 1/2",
    "Native Messaging",
    "rowser doctor --json",
    "never launches Chrome",
    "Exit 1 when a check fails; 0 when all pass.",
    "Rowser pilot 0.0.1 · static preview shell · no live data",
  ]

  test("required honest copy is present verbatim", () => {
    const missing = required.filter((line) => !text.includes(line))
    expect(missing).toEqual([])
    expect((html.match(/<span>hidden<\/span>/g) ?? []).length).toBe(2)
  })

  test("no fake metrics, claims or real refs", () => {
    for (const forbidden of ["//content", "64 slots", "0 Flares", "65%", "0m42s", "Pack ready", "Session ID", "sw-", "github/totp_secret", "8 of 12", "Hunt 2", "Hunt 3", "4 Raptors", "expires in 4 min", "Swarm kernel"]) expect(text).not.toContain(forbidden)
    for (const forbidden of [/Online/, /Ready/, /Connected/, /Started/, /Updated/]) expect(text).not.toMatch(forbidden)
    expect(text).not.toMatch(timerLike)
    expect(text).not.toMatch(/\d+\s*%/)
    expect(text).not.toMatch(/\b\d+\s+Raptors\b/)
    expect(text).not.toMatch(/\b\d+\s+of\s+\d+\s+targets\b/)
    expect(text).not.toMatch(/\bGA\b/i)
  })

  test("general release and bearer token are only negated", () => {
    for (const match of text.matchAll(/general release/g)) expect(text.slice(Math.max(0, match.index - 10), match.index)).toMatch(/not an?\s+$/i)
    for (const match of text.matchAll(/bearer/gi)) expect(text.slice(Math.max(0, match.index - 60), match.index)).toMatch(/(?:\bno\b|\bwithout\b|\bnot\b)[^.]*$/i)
  })
})

describe("ui shell product surface", () => {
  test("desktop top tab strip carries only the four destinations", () => {
    const header = /<header>([\s\S]*?)<\/header>/.exec(html)?.[1] ?? ""
    const nav = /<nav[^>]*>([\s\S]*?)<\/nav>/.exec(html)?.[1] ?? ""
    expect(header).toContain("<nav aria-label=Primary>")
    expect([...nav.matchAll(/<a /g)]).toHaveLength(4)
    expect(nav).not.toContain("<button")
    expect(nav).not.toContain("+")
    expect(css).toMatch(/header nav a\s*\{[^}]*border-radius:\s*10px 10px 0 0/)
    expect(css).toMatch(/header nav a\[aria-current="page"\]\s*\{[^}]*background:\s*var\(--rs-surface\)[^}]*box-shadow:\s*inset 0 3px 0 var\(--rs-accent\)/)
  })

  test("mobile bottom nav keeps four targets, safe area and no overflow", () => {
    expect(css).toMatch(/header nav\s*\{[^}]*position:\s*fixed;[^}]*inset:\s*auto 0 0;/)
    expect(css).toMatch(/grid-template-columns:\s*repeat\(4, minmax\(0, 1fr\)\)/)
    expect(css).toContain("padding-bottom: env(safe-area-inset-bottom)")
    expect(css).toContain("padding-bottom: calc(72px + env(safe-area-inset-bottom))")
    expect(css).toMatch(/header nav a\s*\{[^}]*min-width:\s*0/)
    expect(css).toMatch(/header nav a\s*\{[^}]*min-height:\s*56px/)
    expect(css).toMatch(/header nav a\[aria-current="page"\]\s*\{[^}]*background:\s*var\(--rs-accent-soft\)/)
    expect(css).not.toMatch(/header nav a\s*\{[^}]*min-width:\s*[4-9]\d\dpx/)
    expect(css).toMatch(/code\s*\{[^}]*overflow-wrap:\s*anywhere/)
  })

  test("intent launch tile is static, non-interactive and honestly disabled", () => {
    const hunts = /<section id=hunts[\s\S]*?<\/section>\s*<\/section>/.exec(html)?.[0] ?? ""
    expect(hunts).toContain("<h1 id=hunts-title tabindex=-1>What are we running after today?</h1>")
    expect(hunts).toMatch(/<button type=button disabled aria-disabled=true aria-describedby=hunt-action-note>→ Hunt<\/button>/)
    expect(hunts).toContain("<p id=hunt-action-note>Static preview — no intent field, planner, or launch in pilot 0.0.1; controls disabled.</p>")
    expect(hunts.toLowerCase()).not.toMatch(/<(form|input|textarea|select)\b/)
    expect(hunts).not.toMatch(/vault:\/\/airline|HUNT-\d|SP-RJ/)
  })

  test("progressive disclosure uses native details/summary without open state", () => {
    const details = html.match(/<details\b/g) ?? []
    expect(details.length).toBeGreaterThanOrEqual(5)
    expect(html.match(/<summary>/g) ?? []).toHaveLength(details.length)
    expect(html).not.toMatch(/<details[^>]*\sopen/)
    const summaries = [...html.matchAll(/<summary>([^<]+)<\/summary>/g)].map((match) => match[1])
    expect(summaries).toContain("Known limits")
    expect(summaries).toContain("Open operator decisions")
    expect(summaries).toContain("Setup — planned scope")
    expect(summaries).toContain("Doctor")
    expect(summaries).toContain("Technical notes")
    expect(css).toMatch(/summary\s*\{[^}]*min-height:\s*var\(--rs-target-min\)/)
    expect(css).toMatch(/details\[open\] > summary/)
  })

  test("one consistent English UI with calm product copy", () => {
    expect(html).toMatch(/<html lang=en>/)
    for (const pt of ["próximo", "configurações", "nenhum", "referências", "automações", "relatórios", "salvo"])
      expect(text.toLowerCase()).not.toContain(pt)
    expect(html).not.toMatch(/[ãõçáéíóúâêô]/i)
    expect(text).toContain("What are we running after today?")
    expect(text).not.toMatch(/HUNT-\d|SP-RJ|airline\/|Pack ready|Flank:/)
  })
})

describe("ui shell router", () => {
  test("hash router only toggles hidden, aria-current and heading focus", () => {
    expect(router).toContain("hashchange")
    expect(router).toContain("location.hash")
    expect(router).toContain("section.hidden")
    expect(router).toContain("aria-current")
    expect(router).toContain("preventScroll: true")
    expect(router).not.toMatch(/(?:pushState|replaceState|location\.hash\s*=|location\.assign|location\.replace)/)
    for (const forbidden of ["fetch", "XMLHttpRequest", "WebSocket", "EventSource", "sendBeacon", "localStorage", "sessionStorage", "indexedDB", "caches", "serviceWorker", "document.cookie", "navigator.clipboard", "Bearer", "Authorization", "rstr1", "jti", "innerHTML", "outerHTML", "insertAdjacentHTML", "document.write", "eval", "Function(", "setTimeout", "setInterval", "requestAnimationFrame", "Date.now", "new Date"])
      expect(router).not.toContain(forbidden)
    expect(router.match(/textContent/g)).toBeNull()
  })
})

describe("ui shell styles", () => {
  test("hidden guard, focus ring and motion floor", () => {
    expect(css).toMatch(/\[hidden\]\s*\{\s*display:\s*none\s*!important;\s*\}/)
    expect(css).toMatch(/@media \(scripting: none\)/)
    expect(css).toMatch(/:focus-visible\s*\{[^}]*outline:\s*3px solid var\(--rs-accent-text\);[^}]*outline-offset:\s*2px;/)
    expect(css).not.toMatch(/outline:\s*(?:none|0)(?!\s*[;}])/)
    expect(css).toMatch(/@media \(prefers-reduced-motion: reduce\)/)
    expect(css).toMatch(/@media \(prefers-color-scheme: dark\)/)
    expect(css).toContain("--rs-ok: #75e0a7")
    expect(css).toContain("--rs-warn: #fec84b")
    expect(css).toContain("--rs-danger: #fda29b")
  })

  test("mobile bottom nav, safe area and targets", () => {
    expect(css).toContain("--rs-target-min: 44px")
    expect(css).toMatch(/@media \(max-width: 720px\)/)
    expect(css).toMatch(/padding-bottom:\s*env\(safe-area-inset-bottom\)/)
    expect(css).toMatch(/padding-bottom:\s*calc\(72px \+ env\(safe-area-inset-bottom\)\)/)
    expect(css).toMatch(/nav a\s*\{[^}]*min-height:\s*var\(--rs-target-min\)/)
    expect(css).toMatch(/nav a\s*\{[^}]*min-height:\s*56px/)
    expect(css).toMatch(/button\s*\{[^}]*min-height:\s*var\(--rs-target-min\)/)
  })

  test("flat, local, system-font CSS with AA accents", () => {
    for (const forbidden of ["linear-gradient", "radial-gradient", "@keyframes", "filter: blur", "@font-face", "url(http", "@import"])
      expect(css).not.toContain(forbidden)
    expect(css).toContain("system-ui")
    expect(css).toContain("--rs-rust-strong")
    expect(css).not.toMatch(/color:\s*var\(--rs-fg-muted\)/)
    expect(css.toLowerCase()).not.toContain("color: #94a3b8")
    expect(css).not.toMatch(/background:\s*#d9531e[^}]*color:\s*#fff/i)
    expect(css).toMatch(/button\s*\{[^}]*color:\s*var\(--rs-accent-text\)/)
  })
})

describe("ui shell assets", () => {
  test("official swarm marks are byte copies", () => {
    for (const file of ["swarm-icon-16.png", "swarm-icon-32.png"]) {
      const copied = readBytes(`ui/assets/${file}`)
      expect(copied.equals(readBytes(`docs/rowser/assets/v1/${file}`))).toBe(true)
    }
    expect(readBytes("ui/assets/swarm-icon-16.png").length).toBe(607)
    expect(readBytes("ui/assets/swarm-icon-32.png").length).toBe(1683)
    const icons = readBytes("ui/assets/swarm-icon-16.png").length + readBytes("ui/assets/swarm-icon-32.png").length
    expect(icons).toBeLessThanOrEqual(UI_BUDGET.icons)
  })
})

describe("ui-budget validator", () => {
  type Fixture = { files: Record<string, string>; build?: unknown; index?: string }
  const fixture = ({ files, build, index }: Fixture) => {
    const dir = mkdtempSync(path.join(os.tmpdir(), "ui-budget-"))
    tempDirs.push(dir)
    mkdirSync(path.join(dir, "assets"), { recursive: true })
    for (const [name, body] of Object.entries(files)) {
      mkdirSync(path.dirname(path.join(dir, name)), { recursive: true })
      writeFileSync(path.join(dir, name), body)
    }
    if (index !== undefined) writeFileSync(path.join(dir, "index.html"), index)
    if (build !== undefined) writeFileSync(path.join(dir, "ui-build.json"), JSON.stringify(build))
    return dir
  }
  const entry = (file: string, bytes: number) => ({ path: file, bytes })
  const goodIndex = '<link rel=stylesheet href=/ui/assets/a-1.css><script src=/ui/assets/a-1.js></script>'
  const goodBuild = (files: { path: string; bytes: number }[]) => ({ build: "test", version: "9.9.9", files, totalBytes: files.reduce((sum, file) => sum + file.bytes, 0) })

  test("a well-formed bundle passes", () => {
    const files = [entry("index.html", goodIndex.length), entry("assets/a-1.css", 10), entry("assets/a-1.js", 20)]
    expect(uiProblems({ files: [...files, entry("ui-build.json", 50)], build: goodBuild(files), indexHtml: goodIndex, expectedVersion: "9.9.9" })).toEqual([])
  })

  test("over-budget categories fail", () => {
    const files = [entry("index.html", 6), entry("assets/a-1.css", 10)]
    const problems = uiProblems({ files, build: goodBuild(files), indexHtml: goodIndex, expectedVersion: "9.9.9", budget: { ...UI_BUDGET, index: 5 } })
    expect(problems.some((problem) => problem.includes("index is 6 B"))).toBe(true)
  })

  test("missing evidence, version and totalBytes fail", () => {
    const files = [entry("index.html", goodIndex.length)]
    expect(uiProblems({ files, build: undefined, indexHtml: goodIndex, expectedVersion: "9.9.9" }).join("\n")).toContain("ui-build.json is missing")
    expect(uiProblems({ files, build: { files, totalBytes: files[0]!.bytes }, indexHtml: goodIndex, expectedVersion: "9.9.9" }).join("\n")).toContain("has no version")
    expect(uiProblems({ files, build: { version: "9.9.9", files }, indexHtml: goodIndex, expectedVersion: "9.9.9" }).join("\n")).toContain("has no totalBytes")
    expect(uiProblems({ files, build: { version: "1.0.0", files, totalBytes: files[0]!.bytes }, indexHtml: goodIndex, expectedVersion: "9.9.9" }).join("\n")).toContain("differs from the release version")
  })

  test("a referenced asset must exist and be listed", () => {
    const files = [entry("index.html", goodIndex.length)]
    const problems = uiProblems({ files, build: goodBuild(files), indexHtml: goodIndex, expectedVersion: "9.9.9" }).join("\n")
    expect(problems).toContain("assets/a-1.css, which is not in ui-dist")
    expect(problems).toContain("assets/a-1.js, which is not in ui-dist")
  })

  test("source maps, pairing files and unlisted files fail", () => {
    const files = [entry("index.html", goodIndex.length), entry("assets/a-1.css", 10), entry("assets/a-1.js", 20), entry("assets/a-1.js.map", 1)]
    let problems = uiProblems({ files, build: goodBuild(files.slice(0, 3)), indexHtml: goodIndex, expectedVersion: "9.9.9" }).join("\n")
    expect(problems).toContain("source map")
    expect(problems).toContain("assets/a-1.js.map, which ui-build.json does not list")
    const pairing = [entry("index.html", goodIndex.length), entry("relay-pairing.json", 2)]
    problems = uiProblems({ files: pairing, build: goodBuild(pairing), indexHtml: goodIndex, expectedVersion: "9.9.9" }).join("\n")
    expect(problems).toContain("relay-pairing.json")
    const upperPairing = [entry("index.html", goodIndex.length), entry("assets/Relay-Pairing.JSON", 2)]
    problems = uiProblems({ files: upperPairing, build: goodBuild(upperPairing), indexHtml: goodIndex, expectedVersion: "9.9.9" }).join("\n")
    expect(problems.toLowerCase()).toContain("relay-pairing.json")
    const hidden = [entry("index.html", goodIndex.length), entry("assets/.hidden.js", 1)]
    problems = uiProblems({ files: hidden, build: goodBuild(hidden), indexHtml: goodIndex, expectedVersion: "9.9.9" }).join("\n")
    expect(problems).toContain("hidden path")
  })

  test("the fallback placeholder never ships", () => {
    const index = '<div data-ui-fallback="1">UI not built</div>'
    const files = [entry("index.html", index.length)]
    expect(uiProblems({ files, build: goodBuild(files), indexHtml: index, expectedVersion: "9.9.9" }).join("\n")).toContain("ui-fallback placeholder")
  })

  test("external references in the served index fail", () => {
    const index = '<script src=https://cdn.example.com/a.js></script>'
    const files = [entry("index.html", index.length)]
    expect(uiProblems({ files, build: goodBuild(files), indexHtml: index, expectedVersion: "9.9.9" }).join("\n")).toContain("only #fragments and /ui/assets/ are allowed")
  })

  test("uiDirProblems reads a real directory", () => {
    const dir = fixture({ files: { "assets/a-1.css": "c".repeat(10), "assets/a-1.js": "j".repeat(20) }, index: goodIndex })
    const files = uiDirFiles(dir)
    writeFileSync(path.join(dir, "ui-build.json"), JSON.stringify(goodBuild(files)))
    expect(uiDirProblems(dir, "9.9.9")).toEqual([])
    expect(uiDirProblems(dir, "1.2.3").join("\n")).toContain("differs from the release version")
  })
})

// The check job runs `bun test` before build:ui, so the built shell is validated only when it exists.
if (existsSync(path.join(uiDist, "index.html"))) {
  describe("built ui-dist", () => {
    const files = uiDirFiles(uiDist)
    const distIndex = readFileSync(path.join(uiDist, "index.html"), "utf8")
    const distText = textOf(distIndex)
    const distCss = files.filter((file) => file.path.endsWith(".css")).map((file) => readFileSync(path.join(uiDist, file.path), "utf8")).join("\n")
    const distJs = files.filter((file) => file.path.endsWith(".js")).map((file) => readFileSync(path.join(uiDist, file.path), "utf8")).join("\n")
    const build = JSON.parse(readFileSync(path.join(uiDist, "ui-build.json"), "utf8")) as { version: string; files: { path: string; bytes: number }[]; totalBytes: number }

    test("passes the shared budget validator", () => {
      expect(uiDirProblems(uiDist, version)).toEqual([])
      expect(distIndex).not.toMatch(/>\s+</)
      expect(distIndex.trim()).toBe(distIndex)
      expect(build.files.find((file) => file.path === "index.html")?.bytes).toBe(Buffer.byteLength(distIndex, "utf8"))
    })

    test("stays inside every measured budget", () => {
      const bytes = uiBytes(files)
      expect(build.version).toBe(version)
      expect(bytes.index).toBeLessThanOrEqual(UI_BUDGET.index)
      expect(bytes.css).toBeLessThanOrEqual(UI_BUDGET.css)
      expect(bytes.js).toBeLessThanOrEqual(UI_BUDGET.js)
      expect(bytes.icons).toBeLessThanOrEqual(UI_BUDGET.icons)
      expect(bytes.total).toBeLessThanOrEqual(UI_BUDGET.total)
      expect(build.totalBytes).toBe(bytes.total)
    })

    test("contains only the shell and copied brand assets", () => {
      for (const file of files) expect(UI_ALLOWED_EXTENSIONS as readonly string[]).toContain(path.extname(file.path).toLowerCase())
      expect(files.some((file) => file.path.endsWith(".map"))).toBe(false)
      expect(files.some((file) => file.path.endsWith("relay-pairing.json"))).toBe(false)
      expect(files.some((file) => /vision|wireframe|screenshot|prototype/i.test(file.path))).toBe(false)
      expect(distIndex).not.toContain("ui-build.json")
      expect(files.filter((file) => file.path.endsWith(".png")).map((file) => file.bytes).sort((a, b) => a - b)).toEqual([607, 1683])
    })

    test("serves the same honest copy and no external resources", () => {
      for (const forbidden of ["//content", "64 slots", "0 Flares", "65%", "0m42s", "Pack ready", "Session ID", "sw-", "github/totp_secret"]) expect(distText).not.toContain(forbidden)
      for (const forbidden of [/Online/, /Ready/, /Connected/, /Started/, /Updated/]) expect(distText).not.toMatch(forbidden)
      expect(distText).not.toMatch(timerLike)
      expect(distText).not.toMatch(/\d+\s*%/)
      expect(distText).not.toMatch(/\bGA\b/i)
      for (const value of [...attributes(distIndex, "href"), ...attributes(distIndex, "src")]) expect(value.startsWith("#") || value.startsWith("/ui/assets/")).toBe(true)
      for (const forbidden of ["fetch", "XMLHttpRequest", "WebSocket", "localStorage", "serviceWorker", "innerHTML", "setTimeout"])
        expect(distJs).not.toContain(forbidden)
      expect(distCss).not.toContain("url(http")
      expect(distIndex).not.toMatch(/data-ui-fallback="1"/)
      expect(distIndex).toContain("What are we running after today?")
      expect(distIndex).toContain("→ Hunt")
      expect(distIndex).toMatch(/<details>/)
      expect(distIndex).toContain("<summary>Doctor</summary>")
      expect(distIndex).not.toMatch(/\sstyle\s*=|\son[a-z]+\s*=/i)
    })
  })
}
