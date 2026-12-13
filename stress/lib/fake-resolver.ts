// Fake HTTP secret resolver for the stress box (`fill-secret-*` scenarios; stress-design report §4.1/§4.2).
//
// The runner starts it in-process (see run-scenarios.ts) so the fill_secret scenarios can read per-ref
// dispense counters directly; it can also be run standalone for debugging:
//
//   BROWSE_STRESS_SECRET=<sentinel> node stress/lib/fake-resolver.ts [--port 4599]
//
// The sentinel comes from the environment only (the wrapper exports it from a mode-600 file; never argv,
// never logs). Nothing here logs a value: the only output is `{ref, frame_origin, status, valueLen}` in
// standalone mode, and the counters map. Error bodies carry a synthetic DECOY string on purpose -- the
// scenarios assert it never reaches tool output (the Rust client forwards status only, never the body).
import http from "node:http"

export const DECOY = "DECOY-CANARY-err-body-do-not-print"
/** PIN4-class canary for the `good-pin` mode (synthetic; scrubbed at any length by the tab registry). */
export const PIN4 = "7392"
/** Happy-path ref used by every fill-secret scenario (mode keyed on the last path segment, minus `stress-`). */
export const GOOD_REF = "vault://browser/stress-good"
export const PIN_REF = "vault://browser/stress-good-pin"

export type FakeResolver = {
  url: string
  counts: (ref: string) => number
  total: () => number
  close: () => Promise<void>
}

export async function startFakeResolver(opts: {
  port: number
  sentinel: string
  origin: string
  token?: string | undefined
  log?: boolean | undefined
}): Promise<FakeResolver> {
  const byRef = new Map<string, number>()
  const server = http.createServer(async (request, response) => {
    if (request.method !== "POST" || request.url !== "/resolve") {
      response.writeHead(404, { "content-type": "application/json" })
      return response.end(JSON.stringify({ error: "not found" }))
    }
    if (opts.token && request.headers.authorization !== `Bearer ${opts.token}`) {
      response.writeHead(401, { "content-type": "application/json" })
      return response.end(JSON.stringify({ error: "unauthorized" }))
    }
    let body = ""
    for await (const chunk of request) body += chunk
    let ref = ""
    let frameOrigin: unknown = null
    try {
      const parsed = JSON.parse(body)
      ref = typeof parsed.ref === "string" ? parsed.ref : ""
      frameOrigin = parsed.frame_origin ?? null
    } catch {
      ref = ""
    }
    byRef.set(ref, (byRef.get(ref) ?? 0) + 1)
    const mode = (ref.split("/").pop() ?? "").replace(/^stress-/, "")
    const send = (status: number, payload: unknown, type = "application/json") => {
      const text = typeof payload === "string" ? payload : JSON.stringify(payload)
      if (opts.log) console.error(JSON.stringify({ ref, frame_origin: frameOrigin, status, valueLen: type === "application/json" ? String((payload as { value?: unknown })?.value ?? "").length : 0 }))
      response.writeHead(status, { "content-type": type })
      response.end(text)
    }
    switch (mode) {
      case "good":
        return send(200, { value: opts.sentinel, origins: [opts.origin] })
      case "good-pin":
        return send(200, { value: PIN4, origins: [opts.origin] })
      case "good-child":
        return send(200, { value: opts.sentinel, origins: [opts.origin.replace("127.0.0.1", "localhost")] })
      case "wrong-origin":
        return send(200, { value: opts.sentinel, origins: ["https://app.example"] })
      case "http-origin":
        return send(200, { value: opts.sentinel, origins: [opts.origin.replace("https://", "http://")] })
      case "err500":
        return send(500, DECOY)
      case "err403":
        return send(403, DECOY)
      case "hang":
        await new Promise((resolve) => setTimeout(resolve, 15_000))
        return send(200, { value: opts.sentinel, origins: [opts.origin] })
      case "malformed":
        return send(200, `not json ${DECOY}`, "text/plain")
      case "empty-value":
        return send(200, { value: "", origins: [opts.origin] })
      case "empty-origins":
        return send(200, { value: opts.sentinel, origins: [] })
      case "big":
        // 70 000 chars exceeds the HttpSecretResolver 64 KiB body cap: pinned fail-closed (oversize),
        // never a partial fill. (The design table guessed "filled"; the shipped cap wins.)
        return send(200, { value: "B".repeat(70_000), origins: [opts.origin] })
      default:
        return send(404, { error: "unknown ref" })
    }
  })
  await new Promise<void>((resolve, reject) => { server.once("error", reject); server.listen(opts.port, "127.0.0.1", resolve) })
  return {
    url: `http://127.0.0.1:${opts.port}/resolve`,
    counts: (ref) => byRef.get(ref) ?? 0,
    total: () => [...byRef.values()].reduce((sum, n) => sum + n, 0),
    close: () => new Promise((resolve) => { server.closeAllConnections(); server.close(() => resolve()) }),
  }
}

if (import.meta.url === `file://${process.argv[1]}`) {
  const sentinel = process.env.BROWSE_STRESS_SECRET
  if (!sentinel) throw new Error("BROWSE_STRESS_SECRET is not set (export it from the mode-600 sentinel file; never argv)")
  const port = Number(process.env.BROWSE_STRESS_RESOLVER_PORT) || 4599
  const securePort = Number(process.env.BROWSE_STRESS_SECURE_PORT) || 4511
  const resolver = await startFakeResolver({
    port,
    sentinel,
    origin: `https://127.0.0.1:${securePort}`,
    token: process.env.BROWSE_STRESS_RESOLVER_TOKEN || undefined,
    log: true,
  })
  console.error(`fake resolver on ${resolver.url} (sentinel len=${sentinel.length})`)
}
