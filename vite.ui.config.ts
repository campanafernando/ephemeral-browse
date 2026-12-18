// Builds the P0 static shell (ui/) into rust/crates/browse-relay/ui-dist, which browse-relay's
// build.rs embeds in the relay binary. The route serves only index.html and hashed assets under
// /ui/, so the base is absolute; ui-build.json is evidence for release-check.ts and is never
// referenced by the HTML.
import { readdirSync, readFileSync, statSync, writeFileSync } from "node:fs"
import path from "node:path"
import { fileURLToPath } from "node:url"
import { defineConfig, type Plugin } from "vite"

const root = fileURLToPath(new URL(".", import.meta.url))
const outDir = path.join(root, "rust", "crates", "browse-relay", "ui-dist")
const version = (JSON.parse(readFileSync(path.join(root, "cli", "package.json"), "utf8")) as { version: string }).version
// A release stamps the build; a local build gets an ISO timestamp. Never used by the page.
const build = process.env.OPENCODE_BROWSER_BUILD ?? process.env.ROWSER_UI_BUILD ?? new Date().toISOString()

function walk(dir: string, base = dir): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const full = path.join(dir, entry.name)
    return entry.isDirectory() ? walk(full, base) : [path.relative(base, full).split(path.sep).join("/")]
  })
}

/** Writes ui-build.json {build, version, files, totalBytes} after the bundle is on disk. */
function uiBuildEvidence(): Plugin {
  return {
    name: "rowser-ui-build-evidence",
    apply: "build",
    closeBundle() {
      const files = walk(outDir)
        .filter((file) => file !== "ui-build.json")
        .sort()
        .map((file) => ({ path: file, bytes: statSync(path.join(outDir, file)).size }))
      const totalBytes = files.reduce((sum, file) => sum + file.bytes, 0)
      writeFileSync(path.join(outDir, "ui-build.json"), `${JSON.stringify({ build, version, files, totalBytes }, null, 2)}\n`)
    },
  }
}

/** Collapses whitespace between tags; the index budget is raw bytes and block layout needs none.
 * Runs as a post plugin: vite:build-html emits the final HTML asset during its own generateBundle. */
function uiHtmlMinify(): Plugin {
  return {
    name: "rowser-ui-html-minify",
    apply: "build",
    enforce: "post",
    generateBundle(_options, bundle) {
      for (const file of Object.values(bundle)) {
        if (file.type === "asset" && file.fileName.endsWith(".html")) {
          file.source = String(file.source)
            .replace(/>\s+</g, "><")
            .trim()
        }
      }
    },
  }
}

export default defineConfig({
  root: path.join(root, "ui"),
  base: "/ui/",
  publicDir: false,
  plugins: [uiHtmlMinify(), uiBuildEvidence()],
  build: {
    outDir,
    emptyOutDir: true,
    target: "chrome130",
    minify: true,
    sourcemap: false,
    modulePreload: false,
    assetsInlineLimit: 0,
    rolldownOptions: {
      output: {
        entryFileNames: "assets/[name]-[hash].js",
        chunkFileNames: "assets/[name]-[hash].js",
        assetFileNames: "assets/[name]-[hash][extname]",
      },
    },
  },
})
