import { describe, expect, test } from "bun:test"
import { existsSync, readFileSync, readdirSync, statSync } from "node:fs"
import path from "node:path"

const root = path.resolve(import.meta.dir, "..")
const read = (rel: string) => readFileSync(path.join(root, rel), "utf8")
const bytes = (rel: string) => readFileSync(path.join(root, rel))
const exists = (rel: string) => existsSync(path.join(root, rel))

function walk(relDir: string, extensions: readonly string[]): string[] {
  const out: string[] = []
  const dir = path.join(root, relDir)
  const visit = (current: string) => {
    for (const entry of readdirSync(current)) {
      const full = path.join(current, entry)
      if (statSync(full).isDirectory()) visit(full)
      else if (extensions.some((extension) => entry.endsWith(extension))) out.push(path.relative(root, full))
    }
  }
  if (existsSync(dir)) visit(dir)
  return out.sort()
}

const SIZES = ["16", "32", "192"] as const
const OFFICIAL: Record<string, string> = Object.fromEntries(
  SIZES.map((size) => [size, `docs/rowser/assets/v1/swarm-icon-${size}.png`]),
)

describe("status pages are decoupled from @opencode/ui", () => {
  test("package.json and bun.lock carry no @opencode/ui dependency or transitive leftovers", () => {
    const pkg = JSON.parse(read("package.json")) as {
      dependencies?: Record<string, string>
      devDependencies?: Record<string, string>
    }
    expect(pkg.dependencies?.["@opencode/ui"]).toBeUndefined()
    expect(pkg.devDependencies?.["@opencode/ui"]).toBeUndefined()
    expect(Object.keys(pkg.dependencies ?? {})).toContain("@kobalte/core")
    expect(Object.keys(pkg.dependencies ?? {})).toContain("solid-js")

    const lock = read("bun.lock")
    for (const stale of ["@opencode/ui", "@opencode/util", "katex", "marked", "@pierre/", "@effect/"]) {
      expect(lock, `bun.lock still mentions ${stale}`).not.toContain(stale)
    }
  })

  test("no @opencode/ui imports or CSS, no --v2- vars or -v2 component selectors in src/status", () => {
    const files = walk("src", [".ts", ".tsx", ".css", ".js", ".html"])
    expect(files.length).toBeGreaterThan(0)
    for (const file of files) {
      const text = read(file)
      expect(text, `${file} mentions @opencode/ui`).not.toContain("@opencode/ui")
    }
    for (const file of walk("src/status", [".ts", ".tsx", ".css"])) {
      const text = read(file)
      expect(text, `${file} still has --v2-`).not.toContain("--v2-")
      expect(text, `${file} still has a -v2 data-component selector`).not.toMatch(/data-component="[^"]*-v2/)
      expect(text, `${file} still imports @opencode/ui CSS`).not.toContain("opencode/ui/styles")
    }
    for (const file of walk("src/status", [".css"])) {
      const text = read(file)
      expect(text, `${file} should not use gradients`).not.toMatch(/linear-gradient|radial-gradient/)
      expect(text, `${file} should not bundle fonts`).not.toContain("@font-face")
      expect(text, `${file} should not suppress focus outlines`).not.toMatch(/outline:\s*(none|0)\b/)
    }
  })
})

describe("Rowser tokens and component layer", () => {
  test("tokens.css defines official palette, light/dark parity, focus ring, targets and reduced motion", () => {
    const css = read("src/status/tokens.css")
    for (const color of ["#0F172A", "#D9531E", "#475569", "#94A3B8", "#B23A0F", "#F08A5D", "#F5F6F8", "#FFFFFF"]) {
      expect(css).toContain(color)
    }
    expect(css).toContain("system-ui")
    expect(css).toContain("ui-monospace")
    expect(css).toContain("--rs-accent-text: var(--rs-rust-strong)")
    expect(css).toContain("--rs-on-accent: #FFFFFF")
    expect(css).toContain("--rs-target-min: 44px")
    expect(css).toContain("@media (prefers-color-scheme: dark)")
    expect(css).toContain(":root[data-color-scheme=\"dark\"]")
    expect(css).toContain("--rs-ok: #75E0A7")
    expect(css).toContain("--rs-warn: #FEC84B")
    expect(css).toContain("--rs-danger: #FDA29B")
    expect(css).toContain("--rs-on-accent: #0F172A")
    expect(css).toContain(":focus-visible")
    expect(css).toContain("outline: 3px solid var(--rs-focus-color)")
    expect(css).toContain("outline-offset: 2px")
    expect(css).toContain("--rs-focus-color: var(--rs-rust-strong)")
    expect(css).toContain("--rs-focus-color: var(--rs-rust-on-dark)")
    expect(css).toContain("@media (prefers-reduced-motion: reduce)")
    expect(css).toMatch(/--rs-motion-fast: 0ms/)
    expect(css).toContain("animation: none")
    expect(css).toContain("transition: none")
  })

  test("status CSS keeps contrast tokens honest and never relies on outline:none", () => {
    for (const file of walk("src/status", [".css"])) {
      const text = read(file)
      expect(text, `${file} uses #64748B directly as text`).not.toMatch(/color:\s*#64748B/i)
      expect(text, `${file} uses #94A3B8 directly as text`).not.toMatch(/color:\s*#94A3B8/i)
      expect(text, `${file} uses --rs-fg-muted as meaningful text color`).not.toMatch(/color:\s*var\(--rs-fg-muted\)/)
    }
    const tokens = read("src/status/tokens.css")
    expect(tokens).not.toContain("--rs-fg-muted: #64748B")
  })

  test("components directory owns the imported pieces and only uses Solid + Kobalte", () => {
    const expected = [
      "src/status/components/index.ts",
      "src/status/components/button.tsx",
      "src/status/components/field.tsx",
      "src/status/components/icons.tsx",
      "src/status/components/menu.tsx",
      "src/status/components/select.tsx",
      "src/status/components/switch.tsx",
      "src/status/components/toast.tsx",
      "src/status/components/tooltip.tsx",
      "src/status/components/components.css",
    ]
    for (const file of expected) expect(exists(file), `${file} missing`).toBe(true)

    for (const file of walk("src/status/components", [".ts", ".tsx"])) {
      const text = read(file)
      const specs = [...text.matchAll(/(?:from\s+|import\s*)["']([^"']+)["']/g)].map((match) => match[1])
      for (const spec of specs) {
        if (spec.startsWith(".") || spec.startsWith("./") || spec.startsWith("../")) continue
        expect(
          spec === "solid-js" || spec.startsWith("solid-js/") || spec.startsWith("@kobalte/core"),
          `${file} imports ${spec}`,
        ).toBe(true)
      }
    }

    const index = read("src/status/components/index.ts")
    for (const symbol of ["Button", "Icon", "IconButton", "Field", "TextInput", "Switch", "Select", "Tooltip", "Menu", "Toast", "showToast"]) {
      expect(index).toContain(symbol)
    }
    const icons = read("src/status/components/icons.tsx")
    for (const name of ["refresh", "copy", "check", "info", "\"outline-chevron-down\"", "\"outline-chevron-right\""]) {
      expect(icons).toContain(name)
    }
    expect(icons).toContain("aria-hidden")
    expect(read("src/status/onboarding.tsx")).toContain("from \"@kobalte/core/tabs\"")
  })
})

describe("official Rowser swarm brand assets", () => {
  test("manifest icons and action.default_icon point to byte-identical official sizes", () => {
    const manifest = JSON.parse(read("public/manifest.json")) as {
      icons?: Record<string, string>
      action?: { default_icon?: Record<string, string> }
      key?: string
      name?: string
      permissions?: string[]
      host_permissions?: string[]
      background?: { service_worker?: string; type?: string }
      options_ui?: { page?: string; open_in_tab?: boolean }
    }
    expect(manifest.icons).toEqual({
      "16": "icons/swarm-16.png",
      "32": "icons/swarm-32.png",
      "192": "icons/swarm-192.png",
    })
    expect(manifest.action?.default_icon).toEqual({
      "16": "icons/swarm-16.png",
      "32": "icons/swarm-32.png",
    })
    for (const size of ["16", "32", "192"]) {
      const rel = manifest.icons![size]!
      expect(exists(`public/${rel}`), `public/${rel} missing`).toBe(true)
      expect(bytes(`public/${rel}`).equals(bytes(OFFICIAL[size]!)), `public/${rel} differs from official ${size}`).toBe(true)
    }
    expect(manifest.key).toMatch(/^MIIBIjAN/)
    expect(manifest.name).toBe("OpenCode Browse")
    expect(manifest.permissions).toEqual([
      "debugger",
      "tabs",
      "tabGroups",
      "storage",
      "alarms",
      "webNavigation",
      "webRequest",
      "scripting",
      "notifications",
    ])
    expect(manifest.host_permissions).toEqual(["<all_urls>"])
    expect(manifest.background).toEqual({ service_worker: "background.js", type: "module" })
    expect(manifest.options_ui).toEqual({ page: "settings.html", open_in_tab: true })
  })

  test("only official swarm icons remain and every source reference uses them", () => {
    expect(readdirSync(path.join(root, "public/icons")).sort()).toEqual([
      "swarm-16.png",
      "swarm-192.png",
      "swarm-32.png",
    ])
    const ui = read("src/status/ui.tsx")
    expect(ui).toContain('src="/icons/swarm-32.png"')
    expect(ui).toMatch(/<img\s+src="\/icons\/swarm-32\.png"[^>]*alt=""/)
    for (const file of [
      "src/background/handoff-notice.ts",
      "src/background/toolbar-notice.ts",
      "src/background/debugging-bar-notice.ts",
    ]) {
      const text = read(file)
      expect(text).toContain("icons/swarm-192.png")
      const refs = [...text.matchAll(/icons\/[A-Za-z0-9._-]+/g)].map((match) => match[0])
      expect(refs.length).toBeGreaterThan(0)
      expect(refs.every((ref) => ref === "icons/swarm-192.png")).toBe(true)
    }
    for (const file of [...walk("src", [".ts", ".tsx", ".css"]), ...walk("test", [".ts", ".tsx"])]) {
      const text = read(file)
      expect(text, `${file} references a removed old icon`).not.toMatch(/(?:(?<!swarm-)icon-(?:16|32|48|128)\.png|(?<!swarm-)logo\.svg)/)
    }
  })

  test("status accessibility wiring stays in place", () => {
    const settings = read("src/status/settings.tsx")
    expect(settings).toContain('aria-expanded={advancedOpen()}')
    expect(settings).toContain('aria-controls="advanced-body"')
    expect(settings).toContain('id="advanced-body"')
    expect(settings).toContain('aria-label="Name for agents"')
    expect(settings).toContain('role="group"')
    expect(settings).toContain("aria-labelledby={labelId}")
    expect(settings).toContain("label={`Set by ${variable()} on the relay`}")
    const onboarding = read("src/status/onboarding.tsx")
    expect(onboarding).toContain('aria-label="Install method"')
    expect(onboarding).toContain('aria-live="polite"')
    expect(onboarding).toContain('aria-label={props.label}')
    const relayForm = read("src/status/relay-form.tsx")
    expect(relayForm).toContain("<Field.Label>")
    const toast = read("src/status/components/toast.tsx")
    expect(toast).toContain('aria-live="polite"')
    const tooltip = read("src/status/components/tooltip.tsx")
    expect(tooltip).toContain('aria-describedby={id}')
    expect(tooltip).toContain('role="tooltip"')
  })
})
