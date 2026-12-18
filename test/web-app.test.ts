// Pure-module checks for the functional Rowser web app (no browser, fake fetch/DOM/timers).
import { describe, expect, test } from "bun:test"
import { ApiError, createApi } from "../web/src/api"
import { domainOf, formatDateTime, originOf, pluralize, relativeTime, safeHttpUrl, truncate } from "../web/src/format"
import { messageForCode, msg } from "../web/src/i18n"
import { parseInline, parseMarkdown, renderMarkdown } from "../web/src/markdown"
import { Poller, shouldAcceptSeq } from "../web/src/poll"
import {
  PARALLELISM_KEY,
  STORAGE_ALLOWLIST,
  THEME_KEY,
  acceptChatSnapshot,
  answerDisplayText,
  applyHandoffResult,
  applyMe,
  beginHandoffAction,
  beginRetry,
  beginStop,
  beginSubmit,
  clearThread,
  countPendingHandoffs,
  createInitialState,
  handoffActionFailed,
  isTerminalChat,
  loadChatSucceeded,
  loadParallelism,
  loadTheme,
  normalizeParallelism,
  retryFailed,
  saveParallelism,
  saveTheme,
  selectHandoff,
  setHandoffs,
  setUnauthenticated,
  stopFailed,
  submitFailed,
  submitSucceeded,
  type Agent,
  type AppState,
  type Chat,
  type Handoff,
  type MeResponse,
} from "../web/src/state"

type Call = { url: string; init: RequestInit }

function headerOf(init: RequestInit, name: string): string | null {
  const headers = init.headers
  if (!headers) return null
  if (headers instanceof Headers) return headers.get(name)
  if (Array.isArray(headers)) return headers.find(([key]) => key.toLowerCase() === name.toLowerCase())?.[1] ?? null
  for (const [key, value] of Object.entries(headers)) {
    if (key.toLowerCase() === name.toLowerCase()) return String(value)
  }
  return null
}

function fakeFetch(handler: (url: string, init: RequestInit) => Response | Promise<Response>) {
  const calls: Call[] = []
  const fetchImpl = async (input: string, init?: RequestInit) => {
    const request = init ?? {}
    calls.push({ url: input, init: request })
    return handler(input, request)
  }
  return { calls, fetchImpl }
}

const json = (payload: unknown, status = 200, headers: Record<string, string> = {}) =>
  new Response(JSON.stringify(payload), { status, headers: { "Content-Type": "application/json", ...headers } })

const mePayload = (overrides: Record<string, unknown> = {}) => ({
  ok: true,
  profile: { id: "operator", label: "Operador" },
  api_key: { configured: true, updated_at: "2026-12-18T12:00:00Z", verified: true, key: "should-not-survive" },
  csrf_token: "csrf-1",
  limits: { max_parallel: 4, parallel_choices: ["auto", 3, 5, 10], max_goal_chars: 2000 },
  capabilities: { hunt: true, stop: true, retry: true, handoff_takeover: true, vault_read: true, google: false },
  active_chat_id: null,
  version: "0.0.1",
  ...overrides,
})

const agent = (id: string, index: number, state = "running", overrides: Partial<Agent> = {}): Agent => ({
  id,
  index,
  state,
  origin: "https://example.com",
  activity: "Lendo página",
  result_excerpt: null,
  error: null,
  handoff_id: null,
  started_at: "2026-12-18T12:00:00Z",
  updated_at: "2026-12-18T12:00:05Z",
  ...overrides,
})

const chat = (id: string, seq: number, overrides: Partial<Chat> = {}): Chat => ({
  id,
  parent_chat_id: null,
  goal: "Comparar preços",
  status: "running",
  seq,
  parallelism_requested: 3,
  parallelism_active: 3,
  queued: 0,
  created_at: "2026-12-18T12:00:00Z",
  updated_at: "2026-12-18T12:00:00Z",
  cancel_requested: false,
  answer: null,
  sources: [],
  summary_state: "pending",
  agents: [agent("a1", 1), agent("a2", 2), agent("a3", 3)],
  ...overrides,
})

const handoff = (id: string, overrides: Partial<Handoff> = {}): Handoff => ({
  id,
  chat_id: "chat_1",
  agent_id: "a1",
  agent_index: 1,
  kind: "2fa",
  origin: "https://aws.amazon.com",
  reason: "O site pediu confirmação em duas etapas.",
  activity: "Parou na confirmação",
  steps_done: ["Abriu a página", "Preencheu o formulário"],
  steps_done_count: 2,
  step_failed: null,
  what_agent_tried: "Fez login e chegou à confirmação",
  state: "pending",
  reported_at: "2026-12-18T12:00:00Z",
  acknowledged_at: null,
  expires_at: null,
  actions: ["take", "return", "decline"],
  ...overrides,
})

describe("api client", () => {
  test("getMe sends a cookie GET, normalizes shape and strips unknown key fields", async () => {
    const { calls, fetchImpl } = fakeFetch(() => json(mePayload({ profile: { id: "p1", label: "Operador" } })))
    const api = createApi({ fetchImpl })
    const me = await api.getMe()
    expect(calls).toHaveLength(1)
    expect(calls[0]!.url).toBe("/api/rowser/me")
    expect(calls[0]!.init.method).toBe("GET")
    expect(calls[0]!.init.credentials).toBe("same-origin")
    expect(headerOf(calls[0]!.init, "Authorization")).toBeNull()
    expect(headerOf(calls[0]!.init, "X-CSRF-Token")).toBeNull()
    expect(me.profile).toEqual({ id: "p1", label: "Operador" })
    expect(me.api_key).toEqual({ configured: true, updated_at: "2026-12-18T12:00:00Z", verified: true })
    expect(JSON.stringify(me)).not.toContain("should-not-survive")
    expect(me.csrf_token).toBe("csrf-1")
    expect(me.limits.max_parallel).toBe(4)
    expect(me.capabilities.handoff_takeover).toBe(true)
  })

  test("mutations send CSRF, X-Requested-With panel, JSON content type and no Authorization", async () => {
    const { calls, fetchImpl } = fakeFetch((url, init) => {
      if (url === "/api/rowser/me") return json(mePayload())
      if (url === "/api/rowser/key") return json({ ok: true, api_key: { configured: true, updated_at: "2026-12-18T12:30:00Z", verified: true, value: "fake-value-123" } })
      return json({ ok: false }, 404)
    })
    const api = createApi({ fetchImpl })
    await api.getMe()
    const result = await api.saveKey("fake-value-123")
    const keyCall = calls[1]!
    expect(keyCall.url).toBe("/api/rowser/key")
    expect(keyCall.init.method).toBe("POST")
    expect(keyCall.init.credentials).toBe("same-origin")
    expect(headerOf(keyCall.init, "X-CSRF-Token")).toBe("csrf-1")
    expect(headerOf(keyCall.init, "X-Requested-With")).toBe("panel")
    expect(headerOf(keyCall.init, "Content-Type")).toBe("application/json")
    expect(headerOf(keyCall.init, "Authorization")).toBeNull()
    expect(JSON.parse(String(keyCall.init.body))).toEqual({ api_key: "fake-value-123" })
    expect(result.api_key).toEqual({ configured: true, updated_at: "2026-12-18T12:30:00Z", verified: true })
    expect(JSON.stringify(result)).not.toContain("fake-value-123")

    let deleted: Call | null = null
    const fetch2 = fakeFetch((url, init) => {
      if (url === "/api/rowser/me") return json(mePayload())
      deleted = { url, init }
      return json({ ok: true, api_key: { configured: false } })
    }).fetchImpl
    const api2 = createApi({ fetchImpl: fetch2 })
    await api2.getMe()
    const removed = await api2.deleteKey()
    expect(deleted!.init.method).toBe("DELETE")
    expect(headerOf(deleted!.init, "X-CSRF-Token")).toBe("csrf-1")
    expect(headerOf(deleted!.init, "X-Requested-With")).toBe("panel")
    expect(removed.api_key.configured).toBe(false)
  })

  test("chat, handoff and vault endpoints use the contract paths and normalize payloads", async () => {
    const seen: Call[] = []
    const fetchImpl = async (input: string, init?: RequestInit) => {
      const request = init ?? {}
      seen.push({ url: input, init: request })
      if (input === "/api/rowser/me") return json(mePayload())
      if (input === "/api/rowser/chats" && request.method === "POST") return json({ ok: true, chat: { ...chat("chat_1", 1), sources: ["https://a.example/x", { id: "s2", url: "https://b.example/y", title: "B", domain: "b.example" }, "javascript:alert(1)"] } }, 201)
      if (input.startsWith("/api/rowser/chats?")) return json({ ok: true, chats: [{ id: "chat_1", goal: "g", status: "running", created_at: "2026-12-18T12:00:00Z", agent_counts: { total: 3, done: 1, failed: 0, needs_human: 1 } }] })
      if (input === "/api/rowser/chats/chat_1") return json({ ok: true, chat: chat("chat_1", 2) })
      if (input === "/api/rowser/chats/chat_1/stop") return json({ ok: true, chat: chat("chat_1", 3, { cancel_requested: true }) }, 202)
      if (input === "/api/rowser/chats/chat_1/agents/a2/retry") return json({ ok: true, chat: chat("chat_1", 4) })
      if (input === "/api/rowser/handoffs") return json({ ok: true, handoffs: [{ id: "ho_1", chat_id: "chat_1", agent_id: "a2", agent_index: 2, kind: "2fa", origin: "https://aws.amazon.com", reason: "r", activity: "a", steps_done: 2, step_failed: "s2", what_agent_tried: "t", state: "pending", reported_at: "2026-12-18T12:00:00Z", expires_at: null, actions: ["take", "return", "decline"] }] })
      if (input === "/api/rowser/handoffs/ho_1/take") return json({ ok: true, handoff: { id: "ho_1", chat_id: "chat_1", agent_id: "a2", state: "taken", kind: "2fa", actions: [] }, browser_url: "/", tab_id: null })
      if (input === "/api/rowser/vault") return json({ ok: true, secrets: [{ ref: "vault://browser/example/login", service: "example", field: "login", origin: "https://example.com", updated_at: "2026-12-18T12:00:00Z", version: 2, value: "SHOULD_NOT_LEAVE" }] })
      return json({ ok: false, error: { code: "not_found", message: "x", retryable: false } }, 404)
    }
    const api = createApi({ fetchImpl })
    await api.getMe()
    const created = await api.createChat({ goal: "g", parallelism: "3", parent_chat_id: "chat_0" })
    const createCall = seen.find((call) => call.url === "/api/rowser/chats" && call.init.method === "POST")!
    expect(JSON.parse(String(createCall.init.body))).toEqual({ goal: "g", parallelism: "3", parent_chat_id: "chat_0" })
    expect(created.sources).toEqual([
      { id: "1", url: "https://a.example/x", title: "", domain: "a.example" },
      { id: "s2", url: "https://b.example/y", title: "B", domain: "b.example" },
    ])
    const list = await api.listChats(20)
    expect(seen.some((call) => call.url === "/api/rowser/chats?limit=20")).toBe(true)
    expect(list[0]!.agent_counts.needs_human).toBe(1)
    expect((await api.getChat("chat_1")).seq).toBe(2)
    expect(seen.some((call) => call.url === "/api/rowser/chats/chat_1")).toBe(true)
    expect((await api.stopChat("chat_1")).cancel_requested).toBe(true)
    expect(seen.some((call) => call.url === "/api/rowser/chats/chat_1/stop" && call.init.method === "POST")).toBe(true)
    await api.retryAgent("chat_1", "a2")
    expect(seen.some((call) => call.url === "/api/rowser/chats/chat_1/agents/a2/retry" && call.init.method === "POST")).toBe(true)
    const handoffs = await api.listHandoffs()
    expect(handoffs[0]).toMatchObject({ id: "ho_1", steps_done: [], steps_done_count: 2, step_failed: "s2", what_agent_tried: "t", acknowledged_at: null })
    const taken = await api.handoffAction("ho_1", "take")
    expect(taken.handoff.state).toBe("taken")
    expect(taken.browser_url).toBe("/")
    expect(seen.some((call) => call.url === "/api/rowser/handoffs/ho_1/take" && call.init.method === "POST")).toBe(true)
    const vault = await api.listVault()
    expect(vault).toEqual([{ ref: "vault://browser/example/login", service: "example", field: "login", origin: "https://example.com", updated_at: "2026-12-18T12:00:00Z", version: 2 }])
    expect(JSON.stringify(vault)).not.toContain("SHOULD_NOT_LEAVE")
  })

  test("maps 401/403/409/429/503 and network/abort errors", async () => {
    const unauthorized = createApi({ fetchImpl: fakeFetch(() => json({ error: { code: "unauthorized", message: "x", retryable: false } }, 401)).fetchImpl })
    await expect(unauthorized.getMe()).rejects.toMatchObject({ status: 401, code: "unauthorized" })

    const conflict = createApi({
      fetchImpl: fakeFetch((url, init) => {
        if (url === "/api/rowser/me") return json(mePayload())
        if (init.method === "POST") return json({ error: { code: "chat_active", message: "x", retryable: false, active_chat_id: "chat_live" } }, 409)
        return json({ ok: true })
      }).fetchImpl,
    })
    await conflict.getMe()
    try {
      await conflict.createChat({ goal: "g", parallelism: "auto" })
      throw new Error("expected error")
    } catch (error) {
      expect(error).toBeInstanceOf(ApiError)
      expect(error).toMatchObject({ status: 409, code: "chat_active", activeChatId: "chat_live", retryable: false })
    }

    const limited = createApi({
      fetchImpl: fakeFetch(() => json({ error: { code: "rate_limited", message: "x", retryable: true } }, 429, { "Retry-After": "7" })).fetchImpl,
    })
    await expect(limited.getMe()).rejects.toMatchObject({ status: 429, code: "rate_limited", retryable: true, retryAfter: 7 })

    const unavailable = createApi({
      fetchImpl: fakeFetch(() => json({ error: { code: "upstream_unavailable", message: "x", retryable: true } }, 503)).fetchImpl,
    })
    await expect(unavailable.getMe()).rejects.toMatchObject({ status: 503, code: "upstream_unavailable", retryable: true })

    const network = createApi({ fetchImpl: async () => { throw new TypeError("fetch failed") } })
    await expect(network.getMe()).rejects.toMatchObject({ status: 0, code: "network", retryable: true })

    const abort = createApi({ fetchImpl: async () => { throw Object.assign(new Error("Aborted"), { name: "AbortError" }) } })
    await expect(abort.getMe()).rejects.toMatchObject({ status: 0, code: "aborted", retryable: false })
  })

  test("403 csrf_invalid refreshes /me once and retries the mutation once", async () => {
    let csrf = "csrf-old"
    const posts: string[] = []
    const { calls, fetchImpl } = fakeFetch((url, init) => {
      if (url === "/api/rowser/me") return json(mePayload({ csrf_token: csrf }))
      if (url === "/api/rowser/key") {
        posts.push(headerOf(init, "X-CSRF-Token") ?? "")
        if (posts.length === 1) return json({ error: { code: "csrf_invalid", message: "x", retryable: false } }, 403)
        if (posts.length === 2) return json({ ok: true, api_key: { configured: true } })
        return json({ error: { code: "csrf_invalid", message: "x", retryable: false } }, 403)
      }
      return json({ ok: false }, 404)
    })
    const api = createApi({ fetchImpl })
    await api.getMe()
    csrf = "csrf-new"
    await api.saveKey("fake-value-456")
    expect(calls.map((call) => `${call.init.method} ${call.url}`)).toEqual([
      "GET /api/rowser/me",
      "POST /api/rowser/key",
      "GET /api/rowser/me",
      "POST /api/rowser/key",
    ])
    expect(posts).toEqual(["csrf-old", "csrf-new"])

    let attempts = 0
    const stubborn = createApi({
      fetchImpl: fakeFetch((url, init) => {
        if (url === "/api/rowser/me") return json(mePayload({ csrf_token: "always-bad" }))
        if (url === "/api/rowser/key") {
          attempts += 1
          return json({ error: { code: "csrf_invalid", message: "x", retryable: false } }, 403)
        }
        return json({ ok: false }, 404)
      }).fetchImpl,
    })
    await stubborn.getMe()
    await expect(stubborn.saveKey("fake-value-789")).rejects.toMatchObject({ status: 403, code: "csrf_invalid" })
    expect(attempts).toBe(2)
  })

  test("logout posts to the existing mobile logout route", async () => {
    const { calls, fetchImpl } = fakeFetch(() => json({ ok: true }))
    const api = createApi({ fetchImpl })
    await api.logout()
    expect(calls[0]!.url).toBe("/api/mobile/logout")
    expect(calls[0]!.init.method).toBe("POST")
    expect(calls[0]!.init.credentials).toBe("same-origin")
  })
})

describe("markdown safety and citations", () => {
  test("raw HTML and unsafe link schemes stay text; safe links are created", () => {
    const rawHtml = parseMarkdown('<img src=x onerror=alert(1)> <script>alert(1)</script>')
    expect(rawHtml).toHaveLength(1)
    expect(rawHtml[0]!.type).toBe("paragraph")
    const rawText = JSON.stringify(rawHtml)
    expect(rawText).toContain("<img")
    expect(rawText).not.toContain('"type":"link"')
    for (const input of ["[x](javascript:alert(1))", "[x](data:text/html,hi)", "[x](vbscript:msgbox)", "[x](/relative/path)"]) {
      const blocks = parseMarkdown(input)
      expect(JSON.stringify(blocks)).not.toContain('"type":"link"')
      expect(JSON.stringify(blocks)).toContain("[x]")
    }
    const safe = parseMarkdown("[ok](https://example.com/a)")
    expect(JSON.stringify(safe)).toContain('"type":"link"')
    expect(JSON.stringify(safe)).toContain("https://example.com/a")
  })

  test("citation chips map only existing markers to existing sources", () => {
    const sources = [
      { id: "1", url: "https://one.example/a", title: "One", domain: "one.example" },
      { id: "s2", url: "https://two.example/b", title: "Two", domain: "two.example" },
    ]
    const numeric = parseInline("Claim [1] and [s2]", sources)
    const citations = numeric.filter((node) => node.type === "link" && node.citation)
    expect(citations).toHaveLength(2)
    expect(JSON.stringify(citations)).toContain("https://one.example/a")
    expect(JSON.stringify(citations)).toContain("https://two.example/b")

    const missing = parseInline("Claim [9]", sources)
    expect(missing.some((node) => node.type === "link")).toBe(false)
    expect(JSON.stringify(missing)).toContain("[9]")

    const uncited = parseInline("Plain claim with no markers", sources)
    expect(uncited.some((node) => node.type === "link")).toBe(false)

    const stringSources = parseInline("First [1]", ["https://one.example/a", "javascript:alert(1)"])
    expect(stringSources.some((node) => node.type === "link" && node.citation && node.href === "https://one.example/a")).toBe(true)
    const badMarker = parseInline("Second [2]", ["https://one.example/a", "javascript:alert(1)"])
    expect(badMarker.some((node) => node.type === "link")).toBe(false)
  })

  test("renders through DOM APIs with whitelisted tags and no raw HTML properties", () => {
    type FakeNode = FakeElement | { kind: "text"; text: string }
    interface FakeElement {
      kind: "element"
      tag: string
      attrs: Record<string, string>
      children: FakeNode[]
      textContent: string
      setAttribute(name: string, value: string): void
      appendChild(child: FakeNode): void
    }
    const tags: string[] = []
    const makeDoc = () => ({
      createElement(tag: string): FakeElement {
        tags.push(tag)
        const element: FakeElement = {
          kind: "element",
          tag,
          attrs: {},
          children: [],
          textContent: "",
          setAttribute(name, value) {
            element.attrs[name] = value
          },
          appendChild(child) {
            element.children.push(child)
          },
        }
        Object.defineProperty(element, "innerHTML", {
          get() {
            throw new Error("innerHTML must not be read")
          },
          set() {
            throw new Error("innerHTML must not be set")
          },
        })
        return element
      },
      createTextNode(text: string): FakeNode {
        return { kind: "text", text }
      },
      createDocumentFragment() {
        const children: FakeNode[] = []
        return {
          kind: "fragment",
          children,
          appendChild(child: FakeNode) {
            children.push(child)
          },
        }
      },
    })
    const doc = makeDoc() as unknown as Document
    const fragment = renderMarkdown(doc, "# Title\n\n<img src=x onerror=alert(1)> **bold** and [link](https://example.com) [1]\n\n- one\n- two\n\n```\ncode\n```", {
      sources: [{ id: "1", url: "https://source.example/x", title: "Source", domain: "source.example" }],
    }) as unknown as { children: FakeNode[] }
    expect(fragment.children.length).toBeGreaterThanOrEqual(4)
    expect(tags).not.toContain("img")
    expect(tags).not.toContain("script")
    expect(tags).toContain("a")
    expect(tags).toContain("strong")
    expect(tags).toContain("pre")
    const serialized = JSON.stringify(fragment)
    expect(serialized).toContain("<img src=x onerror=alert(1)>")
    expect(serialized).not.toContain("javascript:")
    const anchors = (fragment.children as FakeElement[]).flatMap(function collect(node: FakeNode): FakeElement[] {
      if (node.kind === "text") return []
      return [node, ...node.children.flatMap(collect)]
    }).filter((element) => element.tag === "a")
    expect(anchors.map((element) => element.attrs.href)).toEqual(["https://example.com/", "https://source.example/x"])
    expect(anchors.every((element) => element.attrs.rel === "noopener noreferrer" && element.attrs.target === "_blank")).toBe(true)
    expect(anchors[1]!.attrs.class).toBe("cite")
  })
})

describe("format helpers", () => {
  test("relative time, date time and invalid input", () => {
    const now = Date.parse("2026-12-18T12:00:00Z")
    expect(relativeTime("2026-12-18T11:59:30Z", now)).toBe("agora")
    const rtf = new Intl.RelativeTimeFormat("pt-BR", { numeric: "always" })
    expect(relativeTime("2026-12-18T11:55:00Z", now)).toBe(rtf.format(-5, "minute"))
    expect(relativeTime("2026-12-18T10:00:00Z", now)).toBe(rtf.format(-2, "hour"))
    expect(relativeTime("2026-12-15T12:00:00Z", now)).toBe(rtf.format(-3, "day"))
    expect(relativeTime("2026-12-01T12:00:00Z", now)).toMatch(/^\d{2}\/\d{2}$/)
    expect(relativeTime("not-a-date", now)).toBe("—")
    expect(relativeTime(null, now)).toBe("—")
    expect(formatDateTime("2026-12-18T12:00:00Z")).toMatch(/\d{2}\/\d{2}.*\d{2}:\d{2}/)
    expect(formatDateTime("nope")).toBe("—")
  })

  test("domain, origin, URL validation, truncate and pluralization", () => {
    expect(domainOf("https://aws.amazon.com/login?x=1")).toBe("aws.amazon.com")
    expect(domainOf("http://user:pass@example.com/x")).toBe("")
    expect(domainOf("javascript:alert(1)")).toBe("")
    expect(domainOf("not a url")).toBe("")
    expect(originOf("https://aws.amazon.com/login?x=1")).toBe("https://aws.amazon.com")
    expect(originOf("data:text/plain,hi")).toBe("")
    expect(safeHttpUrl(" https://example.com/a ")).toBe("https://example.com/a")
    expect(safeHttpUrl("javascript:alert(1)")).toBeNull()
    expect(safeHttpUrl("data:text/html,hi")).toBeNull()
    expect(safeHttpUrl("https://user:pass@example.com")).toBeNull()
    expect(safeHttpUrl("/relative")).toBeNull()
    expect(truncate("abcdefgh", 5)).toBe("abcd…")
    expect(truncate("abc", 5)).toBe("abc")
    expect(pluralize(1, "agente", "agentes")).toBe("1 agente")
    expect(pluralize(4, "agente", "agentes")).toBe("4 agentes")
  })
})

describe("state machine and storage", () => {
  test("idle -> submitting -> running -> done transitions and stale seq drop", () => {
    let state = createInitialState()
    expect(state.auth).toBe("loading")
    expect(isTerminalChat(state.activeChat)).toBe(false)
    const me = mePayload() as unknown as MeResponse
    state = applyMe(state, me)
    expect(state.auth).toBe("authenticated")
    expect(state.apiKey).toEqual({ configured: true, updated_at: "2026-12-18T12:00:00Z", verified: true })
    expect(state.csrf).toBe("csrf-1")
    expect(state.profile?.label).toBe("Operador")

    state = beginSubmit(state)
    expect(state.ui.submitting).toBe(true)
    const running = chat("chat_1", 1)
    state = submitSucceeded(state, running)
    expect(state.ui.submitting).toBe(false)
    expect(state.activeChat?.status).toBe("running")
    expect(state.thread).toHaveLength(1)
    expect(state.view).toBe("chat")
    expect(state.routeChatId).toBe("chat_1")

    const done = chat("chat_1", 2, { status: "done", summary_state: "ok", answer: "Resposta [1]", sources: [{ id: "1", url: "https://example.com/a", title: "", domain: "example.com" }] })
    state = acceptChatSnapshot(state, done)
    expect(state.activeChat?.status).toBe("done")
    expect(isTerminalChat(state.activeChat)).toBe(true)
    expect(state.thread[0]!.status).toBe("done")

    const stale = chat("chat_1", 1, { status: "running" })
    const afterStale = acceptChatSnapshot(state, stale)
    expect(afterStale).toBe(state)
    const equal = acceptChatSnapshot(state, chat("chat_1", 2, { status: "running" }))
    expect(equal).toBe(state)
    expect(state.thread[0]!.status).toBe("done")
  })

  test("stop, retry, submit failure and clear/reset transitions", () => {
    let state = applyMe(createInitialState(), mePayload() as unknown as MeResponse)
    state = submitSucceeded(state, chat("chat_1", 1))
    state = beginStop(state)
    expect(state.ui.stopping).toBe(true)
    const stopping = chat("chat_1", 2, { cancel_requested: true })
    state = acceptChatSnapshot(state, stopping, { allowEqual: true })
    expect(state.ui.stopping).toBe(true)
    state = stopFailed(state, "falhou")
    expect(state.ui.stopping).toBe(false)
    expect(state.ui.chatError).toBe("falhou")
    const cancelled = chat("chat_1", 3, { status: "cancelled", cancel_requested: true })
    state = acceptChatSnapshot(state, cancelled, { allowEqual: true })
    expect(isTerminalChat(state.activeChat)).toBe(true)
    expect(state.ui.stopping).toBe(false)
    expect(state.ui.chatError).toBe("falhou")
    state = clearThread(state)
    expect(state.thread).toHaveLength(0)
    expect(state.activeChat).toBeNull()

    state = submitSucceeded(state, chat("chat_1", 1))
    state = beginRetry(state, "a2")
    expect(state.ui.retryingAgentId).toBe("a2")
    const retried = chat("chat_1", 2, { agents: [agent("a1", 1), agent("a2", 2, "running"), agent("a3", 3)] })
    state = acceptChatSnapshot(state, retried, { allowEqual: true })
    expect(state.activeChat?.agents[1]!.state).toBe("running")
    state = retryFailed(state, "erro")
    expect(state.ui.retryingAgentId).toBeNull()
    expect(state.ui.chatError).toBe("erro")

    const failed = submitFailed(state, "Chave não reconhecida.", "invalid_api_key", "chat_live")
    expect(failed.ui.composerError).toBe("Chave não reconhecida.")
    expect(failed.ui.composerErrorCode).toBe("invalid_api_key")
    expect(failed.ui.composerErrorChatId).toBe("chat_live")
    expect(failed.ui.submitting).toBe(false)
    expect(loadChatSucceeded(failed, [chat("chat_1", 1)], chat("chat_1", 1)).ui.loadingChat).toBe(false)
  })

  test("handoff counts, active selection, takeover state and no silent drop", () => {
    let state = applyMe(createInitialState(), mePayload() as unknown as MeResponse)
    const h1 = handoff("ho_1")
    const h2 = handoff("ho_2", { agent_id: "a2", agent_index: 2 })
    state = setHandoffs(state, [h1, h2])
    expect(countPendingHandoffs(state.handoffs)).toBe(2)
    expect(state.ui.activeHandoffId).toBe("ho_1")
    expect(state.handoffsLoaded).toBe(true)
    state = selectHandoff(state, "ho_2")
    expect(state.ui.activeHandoffId).toBe("ho_2")
    state = beginHandoffAction(state, "ho_2", "take")
    expect(state.ui.handoffAction).toEqual({ id: "ho_2", action: "take" })
    state = applyHandoffResult(state, { ...h2, state: "taken" }, "Você assumiu esta aba.", "/")
    expect(countPendingHandoffs(state.handoffs)).toBe(1)
    expect(state.takeovers.map((item) => item.id)).toEqual(["ho_2"])
    expect(state.ui.browserLink).toBe("/")
    expect(state.ui.activeHandoffId).toBe("ho_1")
    // server returns only pending ho_1: the taken record and takeover must not vanish silently
    state = setHandoffs(state, [h1])
    expect(state.takeovers.map((item) => item.id)).toEqual(["ho_2"])
    expect(state.handoffs.find((item) => item.id === "ho_2")?.state).toBe("taken")
    // returning clears takeover and records returned state
    state = applyHandoffResult(state, { ...h2, state: "returned" }, "Devolvido ao agente.")
    expect(state.takeovers).toHaveLength(0)
    // a pending item missing from the server list is surfaced as expired, not dropped silently
    state = setHandoffs(state, [])
    const expired = state.handoffs.find((item) => item.id === "ho_1")
    expect(expired?.state).toBe("expired")
    expect(state.handoffs.find((item) => item.id === "ho_2")?.state).toBe("returned")
    state = beginHandoffAction(state, "ho_1", "take")
    state = handoffActionFailed(state, "ho_1", "Este pedido já foi atendido.")
    expect(state.ui.handoffAction).toBeNull()
    expect(state.ui.handoffCardError).toEqual({ id: "ho_1", message: "Este pedido já foi atendido." })
    state = setUnauthenticated(state)
    expect(state.auth).toBe("unauthenticated")
    expect(state.takeovers).toHaveLength(0)
    expect(state.handoffs).toHaveLength(0)
  })

  test("answer fallback text prefers synthesis and otherwise labels per-agent results", () => {
    const withAnswer = chat("c", 1, { status: "done", answer: "Resposta consolidada", summary_state: "ok" })
    expect(answerDisplayText(withAnswer)).toBe("Resposta consolidada")
    const noSynth = chat("c", 1, {
      status: "done",
      answer: null,
      summary_state: "failed",
      agents: [agent("a1", 1, "done", { result_excerpt: "Resultado 1" }), agent("a2", 2, "failed", { result_excerpt: null }), agent("a3", 3, "done", { result_excerpt: "Resultado 3" })],
    })
    const text = answerDisplayText(noSynth)
    expect(text).toContain("Agente 1: Resultado 1")
    expect(text).toContain("Agente 3: Resultado 3")
    expect(text).not.toContain("Agente 2")
    expect(answerDisplayText(chat("c", 1, { status: "running" }))).toBe("")
  })

  test("storage allowlist is theme and parallelism only, with try/catch fallback", () => {
    expect(STORAGE_ALLOWLIST).toEqual([THEME_KEY, PARALLELISM_KEY])
    expect(STORAGE_ALLOWLIST).toEqual(["rowser.theme", "rowser.parallelism"])
    const store = new Map<string, string>()
    const writes: string[] = []
    const storage = {
      getItem: (key: string) => store.get(key) ?? null,
      setItem: (key: string, value: string) => {
        writes.push(key)
        store.set(key, value)
      },
      removeItem: (key: string) => {
        store.delete(key)
      },
    }
    expect(loadTheme(storage)).toBe("system")
    expect(loadParallelism(storage)).toBe("auto")
    saveTheme("dark", storage)
    saveParallelism("5", storage)
    expect(writes).toEqual(["rowser.theme", "rowser.parallelism"])
    expect(loadTheme(storage)).toBe("dark")
    expect(loadParallelism(storage)).toBe("5")
    storage.setItem("rowser.theme", "neon")
    storage.setItem("rowser.parallelism", "42")
    expect(loadTheme(storage)).toBe("system")
    expect(loadParallelism(storage)).toBe("auto")
    expect(normalizeParallelism("10")).toBe("10")
    expect(normalizeParallelism("7")).toBe("auto")

    const denied = {
      getItem: () => {
        throw new Error("denied")
      },
      setItem: () => {
        throw new Error("denied")
      },
    }
    expect(loadTheme(denied)).toBe("system")
    expect(loadParallelism(denied)).toBe("auto")
    expect(() => saveTheme("light", denied)).not.toThrow()
    expect(() => saveParallelism("3", denied)).not.toThrow()
    expect(() => loadTheme(null)).not.toThrow()
  })
})

describe("poller", () => {
  function fakeClock() {
    let now = 0
    let nextId = 1
    const scheduled = new Map<number, { at: number; fn: () => void; delay: number }>()
    const delays: number[] = []
    const timers = {
      setTimeout(fn: () => void, ms: number) {
        const id = nextId++
        scheduled.set(id, { at: now + ms, fn, delay: ms })
        delays.push(ms)
        return id
      },
      clearTimeout(handle: unknown) {
        scheduled.delete(Number(handle))
      },
      now: () => now,
    }
    const flush = async () => {
      for (let i = 0; i < 6; i++) await Promise.resolve()
    }
    const advance = async (ms: number) => {
      const target = now + ms
      for (;;) {
        const due = [...scheduled.entries()].filter(([, entry]) => entry.at <= target).sort((a, b) => a[1].at - b[1].at)[0]
        if (!due) break
        const [id, entry] = due
        scheduled.delete(id)
        now = entry.at
        entry.fn()
        await flush()
      }
      now = target
      await flush()
    }
    return { timers, delays, advance, flush, pending: () => scheduled.size }
  }

  test("runs on start, reschedules interval, stops on false and aborts on stop", async () => {
    const clock = fakeClock()
    let runs = 0
    let lastSignal: AbortSignal | null = null
    const poller = new Poller({
      intervalMs: 2000,
      timers: clock.timers,
      run: async (signal) => {
        runs += 1
        lastSignal = signal
        return true
      },
    })
    poller.start(true)
    await clock.flush()
    expect(runs).toBe(1)
    expect(clock.delays).toEqual([2000])
    await clock.advance(2000)
    expect(runs).toBe(2)
    expect(clock.pending()).toBe(1)
    expect(lastSignal).not.toBeNull()
    poller.stop()
    expect(clock.pending()).toBe(0)
    await clock.advance(5000)
    expect(runs).toBe(2)

    const onceClock = fakeClock()
    let onceRuns = 0
    const once = new Poller({
      intervalMs: 1000,
      timers: onceClock.timers,
      run: () => {
        onceRuns += 1
        return false
      },
    })
    once.start(true)
    await onceClock.flush()
    expect(onceRuns).toBe(1)
    expect(onceClock.pending()).toBe(0)
    expect(once.active).toBe(false)
  })

  test("stop aborts an in-flight run and ignores its late resolution", async () => {
    const clock = fakeClock()
    let captured: AbortSignal | null = null
    let release: ((value: boolean) => void) | null = null
    const poller = new Poller({
      intervalMs: 1000,
      timers: clock.timers,
      run: (signal) => {
        captured = signal
        return new Promise<boolean>((resolve) => {
          release = resolve
        })
      },
    })
    poller.start(true)
    await clock.flush()
    expect(captured).not.toBeNull()
    poller.stop()
    expect(captured!.aborted).toBe(true)
    const resolve = release as ((value: boolean) => void) | null
    resolve?.(true)
    await clock.flush()
    expect(clock.pending()).toBe(0)
  })

  test("backs off 2/4/8/15/15 seconds on repeated errors", async () => {
    const clock = fakeClock()
    const attempts: number[] = []
    const poller = new Poller({
      intervalMs: 2000,
      timers: clock.timers,
      run: () => {
        throw new Error("boom")
      },
      onError: (_error, attempt) => attempts.push(attempt),
    })
    poller.start(true)
    await clock.flush()
    expect(clock.delays).toEqual([2000])
    await clock.advance(2000)
    expect(clock.delays).toEqual([2000, 4000])
    await clock.advance(4000)
    expect(clock.delays).toEqual([2000, 4000, 8000])
    await clock.advance(8000)
    expect(clock.delays).toEqual([2000, 4000, 8000, 15000])
    await clock.advance(15000)
    expect(clock.delays).toEqual([2000, 4000, 8000, 15000, 15000])
    expect(attempts).toEqual([1, 2, 3, 4, 5])
    poller.stop()
  })

  test("pauses while hidden or offline and resumes on refresh", async () => {
    const clock = fakeClock()
    let visible = true
    let online = true
    let runs = 0
    const poller = new Poller({
      intervalMs: 2000,
      timers: clock.timers,
      isVisible: () => visible,
      isOnline: () => online,
      run: () => {
        runs += 1
        return true
      },
    })
    poller.start(true)
    await clock.flush()
    expect(runs).toBe(1)
    visible = false
    poller.refresh()
    expect(clock.pending()).toBe(0)
    await clock.advance(10000)
    expect(runs).toBe(1)
    visible = true
    poller.refresh()
    await clock.flush()
    expect(runs).toBe(2)
    online = false
    poller.refresh()
    expect(clock.pending()).toBe(0)
    await clock.advance(10000)
    expect(runs).toBe(2)
    online = true
    poller.refresh()
    await clock.flush()
    expect(runs).toBe(3)
    poller.stop()
  })

  test("hidden start does not fetch; triggerNow cancels timer and stale seq is rejected", async () => {
    const clock = fakeClock()
    let visible = false
    let runs = 0
    const poller = new Poller({
      intervalMs: 2000,
      timers: clock.timers,
      isVisible: () => visible,
      run: () => {
        runs += 1
        return true
      },
    })
    poller.start(true)
    await clock.flush()
    expect(runs).toBe(0)
    visible = true
    poller.refresh()
    await clock.flush()
    expect(runs).toBe(1)
    poller.triggerNow()
    await clock.flush()
    expect(runs).toBe(2)
    poller.stop()
    expect(shouldAcceptSeq(0, 1)).toBe(true)
    expect(shouldAcceptSeq(1, 1)).toBe(false)
    expect(shouldAcceptSeq(2, 1)).toBe(false)
    expect(shouldAcceptSeq(2, Number.NaN)).toBe(false)
  })
})

describe("i18n", () => {
  test("closed error messages are pt-BR and never leak server detail", () => {
    expect(messageForCode("invalid_api_key", 422)).toBe("Chave não reconhecida.")
    expect(messageForCode("key_validation_unavailable", 503)).toBe("Não foi possível verificar agora. Tente de novo.")
    expect(messageForCode("chat_active", 409)).toBe("Já existe uma pesquisa em andamento.")
    expect(messageForCode("handoff_busy", 409)).toBe("Não foi possível assumir a aba agora. Tente de novo.")
    expect(messageForCode("unknown_code", 418)).toBe("Algo deu errado. Tente de novo.")
    expect(messageForCode("whatever", 401)).toBe("Entre para pesquisar.")
    expect(msg("handoff.pendingTitle", { n: 2 })).toBe("Precisa de você (2)")
    expect(msg("run.queued", { n: 3 })).toBe("3 na fila")
    expect(msg("takeover.title")).toBe("Você está no controle")
  })
})
