// HTTPS twin of lib/fixtures.ts for the `fill-secret-*` scenarios (stress-design report §4.1).
//
// The real relay refuses every http:// secret fill (https + explicit tab allowlist + resolver pair
// binding), so positive fills on the box need an https origin. The wrapper generates a self-signed
// cert (mode 600, under the run's artifacts dir, never committed) and restarts only the box stress
// Chrome with --ignore-certificate-errors for this phase (stress/exe/chrome.sh, reverted by the
// run-close-scenarios.sh trap; never any other profile).
//
// Verification without plaintext: /secret-form renders only the SHA-256 hex of the sentinel (passed
// in by the runner from its env), and its submit script writes `MATCH len=N` / `MISMATCH len=N` /
// `EMPTY` into #out. The sentinel itself is never rendered into any page.
import { createHash } from "node:crypto"
import fs from "node:fs"
import https from "node:https"

export type SecureFixtures = {
  url: (p: string) => string
  crossUrl: (p: string) => string
  origin: string
  crossOrigin: string
  close: () => Promise<void>
}

const page = (title: string, body: string) =>
  `<!doctype html><html><head><meta charset="utf-8"><title>${title}</title></head><body>${body}</body></html>`

const sha256 = (text: string) => createHash("sha256").update(text).digest("hex")

export async function startSecureFixtures(opts: { port: number; certPath: string; keyPath: string; sentinel: string }): Promise<SecureFixtures> {
  const expected = opts.sentinel ? sha256(opts.sentinel) : ""
  const origin = `https://127.0.0.1:${opts.port}`
  const crossOrigin = `https://localhost:${opts.port}`
  const checkScript = `<script>
    async function check() {
      const out = document.getElementById('out')
      const v = document.getElementById('pw').value
      if (!v) { out.textContent = 'EMPTY'; return }
      const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(v))
      const hex = [...new Uint8Array(digest)].map((b) => b.toString(16).padStart(2, '0')).join('')
      out.textContent = (hex === '${expected}' ? 'MATCH' : 'MISMATCH') + ' len=' + v.length
    }</script>`
  const form = (child = false) => page(child ? "Secret child" : "Secret form", `<label>Password <input id="pw" type="password" aria-label="Password"></label><select id="sel"><option>a</option></select><button id="go" onclick="check()">Submit</button><output id="out">EMPTY</output>${checkScript}`)
  const server = https.createServer({ cert: fs.readFileSync(opts.certPath), key: fs.readFileSync(opts.keyPath) }, (request, response) => {
    const url = new URL(request.url ?? "/", origin)
    const html = (body: string, status = 200) => {
      response.writeHead(status, { "content-type": "text/html; charset=utf-8", "cache-control": "no-store" })
      response.end(body)
    }
    const p = url.pathname
    if (p === "/secret-form") return html(form())
    if (p === "/secret-child") return html(form(true))
    if (p === "/secret-echo") return html(page("Secret echo", `<label>Password <input id="pw" type="password" aria-label="Password"></label><button id="go">Submit</button><output id="out">EMPTY</output><script>
      document.getElementById('go').addEventListener('click', () => {
        const v = document.getElementById('pw').value
        document.getElementById('out').textContent = v
        console.log('echo:', v)
        fetch('/api-echo?v=' + encodeURIComponent(v)).catch(() => undefined)
      })</script>`))
    if (p === "/secret-parent") return html(page("Secret parent", `<h1>Parent</h1><iframe id="f" title="Cross" src="${crossOrigin}/secret-child" width="400" height="200"></iframe>`))
    if (p === "/api-echo") {
      response.writeHead(200, { "content-type": "application/json" })
      return response.end(JSON.stringify({ ok: true, echo: url.searchParams.get("v") ?? "" }))
    }
    return html(page("Not found", "<h1>404</h1>"), 404)
  })
  await new Promise<void>((resolve, reject) => { server.once("error", reject); server.listen(opts.port, "127.0.0.1", resolve) })
  return {
    url: (p) => `${origin}${p}`,
    crossUrl: (p) => `${crossOrigin}${p}`,
    origin,
    crossOrigin,
    close: () => new Promise((resolve) => { server.closeAllConnections(); server.close(() => resolve()) }),
  }
}
