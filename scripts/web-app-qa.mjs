#!/usr/bin/env node
// Headless Chrome QA for the functional Rowser web app (web-dist served by a stub
// same-origin API). Node stdlib + global WebSocket only; axe/pa11y absent -> no WCAG claim.
// Usage: node scripts/web-app-qa.mjs --chrome <chrome> --out <artifacts-dir> [--dist <dir>]
import { spawn } from "node:child_process"
import crypto from "node:crypto"
import fs from "node:fs"
import http from "node:http"
import net from "node:net"
import os from "node:os"
import path from "node:path"
import { fileURLToPath } from "node:url"

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..")
const QA_KEY = "stub-key-for-qa-not-real"
const VAULT_SENTINEL = "VAULT_VALUE_MUST_NOT_RENDER"
const SESSION_COOKIE = "panel_session=qa-session"
const CSRF = "qa-csrf-token"
const FIXED_ISO = "2026-12-18T12:30:00Z"
const REPORTED_ISO = "2026-12-18T12:00:00Z"
const EXPIRES_ISO = "2026-12-18T18:00:00Z"
const CSP =
  "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' blob:; connect-src 'self'; font-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'"
const MIME = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".png": "image/png",
  ".svg": "image/svg+xml",
  ".json": "application/json; charset=utf-8",
  ".webmanifest": "application/manifest+json; charset=utf-8",
}

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms))
const sha256 = (buf) => crypto.createHash("sha256").update(buf).digest("hex")
const scrubTop = (e) => String(e?.stack ?? e?.message ?? e).slice(0, 2000)

function parseArgs(argv) {
  const out = {
    chrome: process.env.ROWSER_CHROME || "",
    outDir: "",
    dist: path.join(repoRoot, "web-dist"),
    minHeadroomMb: 400,
    allowExistingChrome: false,
  }
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i]
    if (arg === "--chrome") out.chrome = argv[++i] || ""
    else if (arg.startsWith("--chrome=")) out.chrome = arg.slice(9)
    else if (arg === "--out") out.outDir = argv[++i] || ""
    else if (arg.startsWith("--out=")) out.outDir = arg.slice(6)
    else if (arg === "--dist") out.dist = argv[++i] || out.dist
    else if (arg.startsWith("--dist=")) out.dist = arg.slice(7)
    else if (arg === "--min-headroom-mb") out.minHeadroomMb = Number(argv[++i] || "400")
    else if (arg === "--allow-existing-chrome") out.allowExistingChrome = true
    else if (arg === "--help" || arg === "-h") {
      console.log("Usage: node scripts/web-app-qa.mjs --chrome <chrome> --out <artifacts-dir> [--dist <dir>]")
      process.exit(0)
    } else {
      throw new Error(`unknown argument: ${arg}`)
    }
  }
  return out
}

function countChrome() {
  let count = 0
  for (const name of fs.readdirSync("/proc")) {
    if (!/^\d+$/.test(name)) continue
    try {
      const comm = fs.readFileSync(`/proc/${name}/comm`, "utf8").trim()
      if (/^(chrome|chromium|google-chrome)/.test(comm)) count += 1
    } catch {
      // process exited while reading
    }
  }
  return count
}

function cgroupHeadroomMb() {
  try {
    const max = Number(fs.readFileSync("/sys/fs/cgroup/memory.max", "utf8").trim())
    const current = Number(fs.readFileSync("/sys/fs/cgroup/memory.current", "utf8").trim())
    const stat = fs.readFileSync("/sys/fs/cgroup/memory.stat", "utf8")
    const inactive = Number(/^inactive_file\s+(\d+)/m.exec(stat)?.[1] ?? 0)
    if (!Number.isFinite(max) || !Number.isFinite(current)) return null
    return Math.max(0, Math.round((max - current + inactive) / 1048576))
  } catch {
    return null
  }
}

function pidsMatching(needle) {
  const pids = []
  for (const name of fs.readdirSync("/proc")) {
    if (!/^\d+$/.test(name)) continue
    try {
      if (fs.readFileSync(`/proc/${name}/cmdline`, "utf8").includes(needle)) pids.push(Number(name))
    } catch {
      // ignore
    }
  }
  return pids
}

function procGroupPids(pgid) {
  const pids = []
  for (const name of fs.readdirSync("/proc")) {
    if (!/^\d+$/.test(name)) continue
    try {
      const stat = fs.readFileSync(`/proc/${name}/stat`, "utf8")
      const parts = stat.slice(stat.lastIndexOf(")") + 2).split(" ")
      if (Number(parts[2]) === pgid) pids.push(Number(name))
    } catch {
      // ignore
    }
  }
  return pids
}

function freePort() {
  return new Promise((resolve, reject) => {
    const srv = net.createServer()
    srv.listen(0, "127.0.0.1", () => {
      const { port } = srv.address()
      srv.close(() => resolve(port))
    })
    srv.on("error", reject)
  })
}

async function terminateGroup(child, pgid, extraMatch) {
  if (!child) return { groupGone: true }
  try {
    process.kill(-pgid, "SIGTERM")
  } catch {
    // already gone
  }
  const deadline = Date.now() + 5000
  while (Date.now() < deadline && procGroupPids(pgid).length > 0) await sleep(60)
  if (procGroupPids(pgid).length > 0) {
    try {
      process.kill(-pgid, "SIGKILL")
    } catch {
      // already gone
    }
  }
  if (extraMatch) {
    for (const pid of pidsMatching(extraMatch)) {
      try {
        process.kill(pid, "SIGKILL")
      } catch {
        // ignore
      }
    }
  }
  const done = Date.now() + 1500
  while (child.exitCode === null && child.signalCode === null && Date.now() < done) await sleep(30)
  return { groupGone: procGroupPids(pgid).length === 0, remaining: procGroupPids(pgid).length }
}

async function waitUntil(what, timeoutMs, probe, intervalMs = 60) {
  const deadline = Date.now() + timeoutMs
  let last = ""
  while (Date.now() < deadline) {
    try {
      const value = await probe()
      if (value) return value
    } catch (error) {
      last = String(error?.message ?? error).slice(0, 200)
    }
    await sleep(intervalMs)
  }
  throw new Error(`timed out waiting for ${what}${last ? ` (${last})` : ""}`)
}

// ---------- CDP ----------
class Cdp {
  constructor(ws) {
    this.ws = ws
    this.nextId = 1
    this.pending = new Map()
    this.listeners = new Set()
    this.closed = false
    ws.addEventListener("message", (event) => {
      const msg = JSON.parse(String(event.data))
      if (typeof msg.id === "number") {
        const entry = this.pending.get(msg.id)
        if (!entry) return
        this.pending.delete(msg.id)
        clearTimeout(entry.timer)
        if (msg.error) entry.reject(new Error(msg.error.message))
        else entry.resolve(msg.result)
      } else {
        for (const listener of this.listeners) listener(msg)
      }
    })
    ws.addEventListener("close", () => {
      this.closed = true
      for (const [, entry] of this.pending) {
        clearTimeout(entry.timer)
        entry.reject(new Error("CDP closed"))
      }
      this.pending.clear()
    })
  }
  static async connect(timeoutMs, port) {
    const version = await fetch(`http://127.0.0.1:${port}/json/version`, { signal: AbortSignal.timeout(timeoutMs) }).then((r) => r.json())
    const ws = new WebSocket(version.webSocketDebuggerUrl)
    await new Promise((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error("CDP connect timeout")), timeoutMs)
      ws.addEventListener("open", () => {
        clearTimeout(timer)
        resolve()
      }, { once: true })
      ws.addEventListener("error", () => {
        clearTimeout(timer)
        reject(new Error("CDP connect failed"))
      }, { once: true })
    })
    return new Cdp(ws)
  }
  send(method, params = {}, sessionId, timeoutMs = 15000) {
    const id = this.nextId++
    return new Promise((resolve, reject) => {
      if (this.closed) return reject(new Error("CDP closed"))
      const timer = setTimeout(() => {
        this.pending.delete(id)
        reject(new Error(`${method} timed out`))
      }, timeoutMs)
      this.pending.set(id, { resolve, reject, timer })
      this.ws.send(JSON.stringify({ id, method, params, ...(sessionId ? { sessionId } : {}) }))
    })
  }
  on(listener) {
    this.listeners.add(listener)
    return () => this.listeners.delete(listener)
  }
  close() {
    try {
      this.ws.close()
    } catch {
      // ignore
    }
  }
}

// ---------- stub API + static server ----------
function clone(value) {
  return JSON.parse(JSON.stringify(value))
}

function createStub() {
  const state = {
    key: { configured: false, updated_at: null, verified: null },
    chats: new Map(),
    handoffs: new Map(),
    nextChat: 1,
    seq: 0,
    requests: [],
    violations: [],
  }
  const nextSeq = () => {
    state.seq += 1
    return state.seq
  }
  const agent = (id, index, agentState, origin, activity, extra = {}) => ({
    id,
    index,
    state: agentState,
    origin,
    activity,
    result_excerpt: null,
    error: null,
    handoff_id: null,
    started_at: REPORTED_ISO,
    updated_at: REPORTED_ISO,
    ...extra,
  })
  const handoff = (id, chatId, agentId, agentIndex, kind, origin, reason, activity, stepsDone, stepFailed, tried) => ({
    id,
    chat_id: chatId,
    agent_id: agentId,
    agent_index: agentIndex,
    kind,
    origin,
    reason,
    activity,
    steps_done: stepsDone,
    step_failed: stepFailed,
    what_agent_tried: tried,
    state: "pending",
    reported_at: REPORTED_ISO,
    acknowledged_at: null,
    expires_at: EXPIRES_ISO,
    actions: ["take", "return", "decline"],
  })
  const bumpChat = (chat, mutate) => {
    mutate(chat)
    chat.seq = (Number(chat.seq) || 0) + 1
    chat.updated_at = new Date().toISOString()
  }
  const createChat = (body) => {
    const n = state.nextChat++
    const id = `chat_qa_${n}`
    const goal = String(body.goal ?? "")
    const parallelism = body.parallelism === "auto" ? 4 : Number(body.parallelism) || 3
    const chat = {
      id,
      parent_chat_id: body.parent_chat_id ?? null,
      goal,
      status: "running",
      seq: 1,
      parallelism_requested: parallelism,
      parallelism_active: Math.min(parallelism, 4),
      queued: 0,
      created_at: new Date().toISOString(),
      updated_at: new Date().toISOString(),
      cancel_requested: false,
      answer: null,
      sources: [],
      summary_state: "pending",
      agents: [],
    }
    if (n === 1) {
      chat.agents = [
        agent("a1", 1, "running", "https://example.com", "Lendo página"),
        agent("a2", 2, "needs_human", "https://aws.amazon.com", "Parou na confirmação", { handoff_id: "ho_1" }),
        agent("a3", 3, "needs_human", "https://github.com", "Aguardando login", { handoff_id: "ho_2" }),
      ]
      state.handoffs.set(
        "ho_1",
        handoff(
          "ho_1",
          id,
          "a2",
          2,
          "2fa",
          "https://aws.amazon.com",
          "O site pediu confirmação em duas etapas.",
          "Parou na confirmação",
          ["Abriu a página de login", "Preencheu usuário e senha"],
          "Código de verificação em duas etapas",
          "Tentou concluir o login na conta de teste",
        ),
      )
      state.handoffs.set(
        "ho_2",
        handoff(
          "ho_2",
          id,
          "a3",
          3,
          "login",
          "https://github.com",
          "O site pediu para entrar na conta.",
          "Aguardando login",
          ["Abriu a página de login"],
          null,
          "Chegou à tela de login",
        ),
      )
    } else if (n === 2) {
      chat.agents = [
        agent("a1", 1, "running", "https://example.org", "Abrindo página"),
        agent("a2", 2, "failed", "https://fail.example", null, { error: "Tempo esgotado" }),
        agent("a3", 3, "queued", null, null),
      ]
    } else {
      chat.agents = [agent("a1", 1, "running", "https://example.org", "Abrindo página")]
    }
    state.chats.set(id, chat)
    return chat
  }
  const handoffsForChat = (chatId) => [...state.handoffs.values()].filter((item) => item.chat_id === chatId)
  const finalizeDone = (chat) => {
    bumpChat(chat, (target) => {
      target.status = "done"
      target.summary_state = "ok"
      target.answer =
        "Comparação consolidada: o plano A custa **US$ 4,25/h** [1] e o plano B aparece em [2].\n\nSem fonte adicional.\n\n- Fonte primária\n- Documentação\n\nVeja também [docs oficiais](https://docs.example.org/guide)."
      target.sources = [
        { id: "1", url: "https://example.com/price", title: "Tabela de preços", domain: "example.com" },
        { id: "2", url: "https://docs.example.org/guide", title: "Guia oficial", domain: "docs.example.org" },
      ]
      for (const item of target.agents) {
        item.state = "done"
        item.activity = "Finalizando"
        if (item.id === "a1") item.result_excerpt = "Plano A US$ 4,25/h"
        else if (item.id === "a2") item.result_excerpt = "Plano B US$ 3,90/h"
        else item.result_excerpt = "Comparação concluída"
      }
    })
  }
  const finalizeCancelled = (chat) => {
    bumpChat(chat, (target) => {
      target.status = "cancelled"
      target.summary_state = "failed"
      target.answer = null
      target.sources = []
      for (const item of target.agents) {
        if (!["done", "failed", "cancelled"].includes(item.state)) item.state = "cancelled"
      }
    })
  }
  const snapshotChat = (chat) => {
    if (chat.id === "chat_qa_1" && chat.status !== "done") {
      const first = state.handoffs.get("ho_1")
      const second = state.handoffs.get("ho_2")
      if (first?.state === "returned" && (second?.state === "returned" || second?.state === "declined")) {
        finalizeDone(chat)
      }
    }
    if (chat.cancel_requested && chat.status === "running") finalizeCancelled(chat)
    return clone(chat)
  }
  const activeChatId = () => {
    for (const chat of state.chats.values()) if (chat.status === "running" && !chat.cancel_requested) return chat.id
    return null
  }
  const sendJson = (res, status, payload) => {
    res.writeHead(status, {
      "Content-Type": "application/json; charset=utf-8",
      "Cache-Control": "no-store",
      "X-Content-Type-Options": "nosniff",
    })
    res.end(JSON.stringify(payload))
  }
  const error = (res, status, code, retryable = false) => {
    sendJson(res, status, { error: { code, message: code, retryable } })
  }
  const readBody = (req) =>
    new Promise((resolve) => {
      const chunks = []
      let size = 0
      req.on("data", (chunk) => {
        size += chunk.length
        if (size <= 65536) chunks.push(chunk)
      })
      req.on("end", () => {
        const text = Buffer.concat(chunks).toString("utf8")
        if (!text) return resolve({})
        try {
          const parsed = JSON.parse(text)
          return resolve(parsed && typeof parsed === "object" && !Array.isArray(parsed) ? parsed : {})
        } catch {
          return resolve({})
        }
      })
    })
  const handleApi = async (req, res, url) => {
    const body = req.method === "GET" ? {} : await readBody(req)
    const headers = req.headers
    state.requests.push({
      method: req.method,
      path: url.pathname + url.search,
      hasAuthHeader: !!(headers["authorization"] || headers["x-api-key"]),
      requestedWith: headers["x-requested-with"] || "",
      csrf: headers["x-csrf-token"] === CSRF ? "match" : headers["x-csrf-token"] ? "mismatch" : "missing",
      contentType: headers["content-type"] || "",
      bodyKeys: Object.keys(body).sort(),
      hasKeyField: typeof body.api_key === "string",
    })
    if (url.pathname === "/api/mobile/logout") {
      req.resume()
      sendJson(res, 200, { ok: true })
      return
    }
    if (!url.pathname.startsWith("/api/rowser/")) return error(res, 404, "not_found")
    if (!String(headers.cookie || "").includes(SESSION_COOKIE)) return error(res, 401, "unauthorized")
    if (req.method !== "GET" && req.method !== "HEAD") {
      if (headers["x-requested-with"] !== "panel" || headers["x-csrf-token"] !== CSRF) {
        state.violations.push(`mutation missing headers: ${req.method} ${url.pathname}`)
        return error(res, 403, "csrf_invalid")
      }
    }
    const pathname = url.pathname
    if (req.method === "GET" && pathname === "/api/rowser/me") {
      return sendJson(res, 200, {
        ok: true,
        profile: { id: "operator", label: "Operador" },
        api_key: state.key,
        csrf_token: CSRF,
        limits: { max_parallel: 4, parallel_choices: ["auto", 3, 5, 10], max_goal_chars: 2000 },
        capabilities: { hunt: true, stop: true, retry: true, handoff_takeover: true, handoff_inline: false, vault_read: true, google: false },
        active_chat_id: activeChatId(),
        version: "0.0.1",
      })
    }
    if (req.method === "POST" && pathname === "/api/rowser/key") {
      if (body.api_key !== QA_KEY) return error(res, 422, "invalid_api_key")
      state.key = { configured: true, updated_at: FIXED_ISO, verified: true }
      return sendJson(res, 200, { ok: true, api_key: state.key })
    }
    if (req.method === "DELETE" && pathname === "/api/rowser/key") {
      state.key = { configured: false, updated_at: null, verified: null }
      return sendJson(res, 200, { ok: true, api_key: state.key })
    }
    if (req.method === "GET" && pathname === "/api/rowser/chats") {
      const chats = [...state.chats.values()]
        .sort((a, b) => String(b.created_at).localeCompare(String(a.created_at)))
        .map((chat) => {
          const counts = { total: chat.agents.length, done: 0, failed: 0, needs_human: 0 }
          for (const item of chat.agents) {
            if (item.state === "done") counts.done += 1
            else if (item.state === "failed") counts.failed += 1
            else if (item.state === "needs_human") counts.needs_human += 1
          }
          return { id: chat.id, goal: chat.goal, status: chat.status, created_at: chat.created_at, agent_counts: counts }
        })
      return sendJson(res, 200, { ok: true, chats })
    }
    if (req.method === "POST" && pathname === "/api/rowser/chats") {
      if (typeof body.goal !== "string" || !body.goal.trim() || body.goal.length > 2000) return error(res, 422, "invalid_goal")
      const chat = createChat(body)
      return sendJson(res, 201, { ok: true, chat: clone(chat) })
    }
    const chatMatch = /^\/api\/rowser\/chats\/([^/]+)(?:\/(stop|agents\/([^/]+)\/retry))?$/.exec(pathname)
    if (chatMatch) {
      const chat = state.chats.get(decodeURIComponent(chatMatch[1]))
      if (!chat) return error(res, 404, "chat_not_found")
      if (req.method === "GET" && !chatMatch[2]) {
        return sendJson(res, 200, { ok: true, chat: snapshotChat(chat) })
      }
      if (req.method === "POST" && chatMatch[2] === "stop") {
        if (["done", "failed", "cancelled", "completed", "stopped"].includes(chat.status)) {
          return sendJson(res, 200, { ok: true, chat: clone(chat) })
        }
        bumpChat(chat, (target) => {
          target.cancel_requested = true
        })
        return sendJson(res, 202, { ok: true, chat: clone(chat) })
      }
      const agentMatch = chatMatch[2] && /^agents\/([^/]+)\/retry$/.exec(chatMatch[2])
      if (req.method === "POST" && agentMatch) {
        const agentId = decodeURIComponent(agentMatch[1])
        const target = chat.agents.find((item) => item.id === agentId)
        if (!target) return error(res, 404, "invalid_request")
        if (target.state !== "failed" && target.state !== "cancelled") return error(res, 409, "invalid_request")
        bumpChat(chat, () => {
          target.state = "running"
          target.activity = "Retomando"
          target.error = null
        })
        return sendJson(res, 200, { ok: true, chat: clone(chat) })
      }
      return error(res, 404, "not_found")
    }
    if (req.method === "GET" && pathname === "/api/rowser/handoffs") {
      const pending = [...state.handoffs.values()].filter((item) => item.state === "pending").map(clone)
      return sendJson(res, 200, { ok: true, handoffs: pending })
    }
    const handoffMatch = /^\/api\/rowser\/handoffs\/([^/]+)\/(take|return|decline)$/.exec(pathname)
    if (req.method === "POST" && handoffMatch) {
      const item = state.handoffs.get(decodeURIComponent(handoffMatch[1]))
      if (!item) return error(res, 404, "handoff_not_found")
      const action = handoffMatch[2]
      const chat = state.chats.get(item.chat_id)
      const targetAgent = chat?.agents.find((entry) => entry.id === item.agent_id)
      if (action === "take") {
        if (item.state !== "pending") return error(res, 409, "handoff_not_pending")
        item.state = "taken"
        item.acknowledged_at = new Date().toISOString()
        return sendJson(res, 200, { ok: true, handoff: clone(item), browser_url: "/", tab_id: null })
      }
      if (!["pending", "taken"].includes(item.state)) return error(res, 409, "handoff_not_pending")
      if (action === "return") {
        item.state = "returned"
        item.acknowledged_at = new Date().toISOString()
        if (chat && targetAgent) {
          bumpChat(chat, () => {
            targetAgent.state = "running"
            targetAgent.activity = "Retomando"
          })
        }
        return sendJson(res, 200, { ok: true, handoff: clone(item), agent_state: "running" })
      }
      item.state = "declined"
      item.acknowledged_at = new Date().toISOString()
      if (chat && targetAgent) {
        bumpChat(chat, () => {
          targetAgent.state = "cancelled"
          targetAgent.activity = null
        })
      }
      return sendJson(res, 200, { ok: true, handoff: clone(item), agent_state: "cancelled" })
    }
    if (req.method === "GET" && pathname === "/api/rowser/vault") {
      return sendJson(res, 200, {
        ok: true,
        secrets: [
          {
            ref: "vault://browser/example/login",
            service: "example",
            field: "login",
            origin: "https://example.com",
            updated_at: REPORTED_ISO,
            version: 2,
            value: VAULT_SENTINEL,
          },
        ],
      })
    }
    return error(res, 404, "not_found")
  }
  return { state, handleApi }
}

function startServer(stub, distDir) {
  const server = http.createServer(async (req, res) => {
    try {
      const url = new URL(req.url || "/", "http://127.0.0.1")
      if (url.pathname.startsWith("/api/")) {
        await stub.handleApi(req, res, url)
        return
      }
      if (url.pathname === "/ui") {
        res.writeHead(308, { Location: "/ui/" })
        res.end()
        return
      }
      if (url.pathname === "/login") {
        res.writeHead(200, { "Content-Type": "text/html; charset=utf-8", "Cache-Control": "no-store" })
        res.end('<!doctype html><html lang="pt-BR"><head><meta charset="utf-8"><title>Login</title></head><body><h1>Login</h1></body></html>')
        return
      }
      if (url.pathname === "/favicon.ico") {
        res.writeHead(204)
        res.end()
        return
      }
      if (url.pathname === "/ui/" || url.pathname === "/ui/index.html") {
        const body = fs.readFileSync(path.join(distDir, "index.html"))
        res.writeHead(200, {
          "Content-Type": "text/html; charset=utf-8",
          "Content-Security-Policy": CSP,
          "X-Content-Type-Options": "nosniff",
          "Referrer-Policy": "no-referrer",
          "X-Frame-Options": "DENY",
          "Cache-Control": "no-store",
        })
        res.end(body)
        return
      }
      if (url.pathname.startsWith("/ui/assets/")) {
        const rel = url.pathname.slice("/ui/".length)
        if (rel.includes("..") || rel.includes("\\")) {
          res.writeHead(404)
          res.end()
          return
        }
        const file = path.resolve(distDir, rel)
        if (!file.startsWith(path.resolve(distDir) + path.sep) || !fs.existsSync(file) || !fs.statSync(file).isFile()) {
          res.writeHead(404)
          res.end()
          return
        }
        const ext = path.extname(file).toLowerCase()
        res.writeHead(200, {
          "Content-Type": MIME[ext] || "application/octet-stream",
          "Content-Security-Policy": CSP,
          "X-Content-Type-Options": "nosniff",
          "Referrer-Policy": "no-referrer",
          "X-Frame-Options": "DENY",
          "Cache-Control": "no-store",
        })
        res.end(fs.readFileSync(file))
        return
      }
      res.writeHead(404, { "Content-Type": "text/plain; charset=utf-8" })
      res.end("not found")
    } catch (error) {
      res.writeHead(500, { "Content-Type": "text/plain; charset=utf-8" })
      res.end(String(error?.message ?? "error"))
    }
  })
  return new Promise((resolve, reject) => {
    server.on("error", reject)
    server.listen(0, "127.0.0.1", () => {
      const { port } = server.address()
      resolve({ server, port })
    })
  })
}

// ---------- QA main ----------
async function main() {
  const args = parseArgs(process.argv.slice(2))
  if (!args.chrome || !args.outDir) throw new Error("--chrome and --out are required")
  if (!fs.existsSync(args.chrome)) throw new Error(`chrome not found: ${args.chrome}`)
  if (!fs.existsSync(path.join(args.dist, "index.html"))) throw new Error(`web-dist not built: ${args.dist}`)
  const headroom = cgroupHeadroomMb()
  if (headroom !== null && headroom < args.minHeadroomMb) {
    console.log(`web-app-qa: SKIP low memory headroom (${headroom} MiB < ${args.minHeadroomMb} MiB)`)
    process.exit(3)
  }
  const existingChrome = countChrome()
  if (existingChrome > 0 && !args.allowExistingChrome) {
    console.log(`web-app-qa: SKIP another Chrome process is running (${existingChrome}); one Chrome lane at a time`)
    process.exit(3)
  }

  const outDir = path.resolve(args.outDir)
  fs.mkdirSync(outDir, { recursive: true, mode: 0o700 })
  const tempBase = fs.existsSync("/tmp/opencode") ? "/tmp/opencode" : os.tmpdir()
  const runRoot = fs.mkdtempSync(path.join(tempBase, ".web-app-qa-"))
  const results = {
    startedAt: new Date().toISOString(),
    dist: args.dist,
    chrome: args.chrome,
    memoryHeadroomMb: headroom,
    axe: {
      present: false,
      detail: "no axe/pa11y executable in PATH and no axe-core/pa11y package checked; no automated WCAG claim",
    },
    checks: {},
    requests: [],
    screenshots: [],
    cleanup: {},
    error: null,
  }
  const scrub = (text) => String(text).split(QA_KEY).join("[redacted]").split(VAULT_SENTINEL).join("[redacted]")
  const assert = (condition, message) => {
    if (!condition) throw new Error(message)
  }

  const stub = createStub()
  let server = null
  let serverPort = 0
  let chrome = null
  let debugPort = 0
  let cdp = null
  let page = null

  try {
    for (const sub of ["home", "config", "data", "state", "cache", "tmp", "profile/Default"]) {
      fs.mkdirSync(path.join(runRoot, sub), { recursive: true, mode: 0o700 })
    }
    const started = await startServer(stub, args.dist)
    server = started.server
    serverPort = started.port
    const base = `http://127.0.0.1:${serverPort}`
    results.base = base

    debugPort = await freePort()
    const chromeLog = path.join(runRoot, "chrome.log")
    const chromeArgs = [
      "--headless=new",
      "--no-sandbox",
      "--disable-dev-shm-usage",
      "--disable-gpu",
      `--user-data-dir=${path.join(runRoot, "profile")}`,
      `--remote-debugging-port=${debugPort}`,
      "--remote-debugging-address=127.0.0.1",
      "--no-first-run",
      "--no-default-browser-check",
      "--password-store=basic",
      "--use-mock-keychain",
      "--disable-background-networking",
      "--disable-component-update",
      "--disable-extensions",
      "--disable-sync",
      "--metrics-recording-only",
      "--window-size=1440,900",
      "--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE localhost, EXCLUDE 127.0.0.1",
      "about:blank",
    ]
    const logFd = fs.openSync(chromeLog, "a", 0o600)
    const chromeChild = spawn(args.chrome, chromeArgs, {
      env: {
        PATH: "/usr/bin:/bin",
        LANG: "C.UTF-8",
        HOME: path.join(runRoot, "home"),
        XDG_CONFIG_HOME: path.join(runRoot, "config"),
        XDG_DATA_HOME: path.join(runRoot, "data"),
        XDG_STATE_HOME: path.join(runRoot, "state"),
        XDG_CACHE_HOME: path.join(runRoot, "cache"),
        TMPDIR: path.join(runRoot, "tmp"),
      },
      stdio: ["ignore", logFd, logFd],
      detached: true,
    })
    fs.closeSync(logFd)
    chrome = { child: chromeChild, pgid: chromeChild.pid, logPath: chromeLog }
    cdp = await waitUntil("Chrome debugging port", 30000, async () => {
      if (chromeChild.exitCode !== null) throw new Error(`chrome exited early code=${chromeChild.exitCode}`)
      try {
        return await Cdp.connect(2000, debugPort)
      } catch {
        return undefined
      }
    }, 200)
    const version = await cdp.send("Browser.getVersion")
    results.chromeVersion = { product: version.product, protocolVersion: version.protocolVersion }

    const { targetId } = await cdp.send("Target.createTarget", { url: "about:blank" })
    const { sessionId } = await cdp.send("Target.attachToTarget", { targetId, flatten: true })
    await cdp.send("Page.enable", {}, sessionId)
    await cdp.send("Runtime.enable", {}, sessionId)
    await cdp.send("Log.enable", {}, sessionId).catch(() => {})
    await cdp.send("Network.enable", {}, sessionId)
    await cdp.send("Emulation.setFocusEmulationEnabled", { enabled: true }, sessionId).catch(() => {})
    await cdp.send("Target.activateTarget", { targetId }).catch(() => {})

    const events = { requests: [], responses: [], failures: [], exceptions: [], consoleErrors: [], logEntries: [], websocketCreated: 0 }
    const resetEvents = () => {
      events.requests.length = 0
      events.responses.length = 0
      events.failures.length = 0
      events.exceptions.length = 0
      events.consoleErrors.length = 0
      events.logEntries.length = 0
      events.websocketCreated = 0
    }
    const off = cdp.on((msg) => {
      if (msg.sessionId !== sessionId) return
      const p = msg.params ?? {}
      if (msg.method === "Network.requestWillBeSent") {
        const headers = p.request?.headers ?? {}
        events.requests.push({
          url: String(p.request?.url ?? ""),
          method: String(p.request?.method ?? ""),
          hasAuth: Object.keys(headers).some((key) => key.toLowerCase() === "authorization" || key.toLowerCase() === "x-api-key"),
        })
      } else if (msg.method === "Network.responseReceived") {
        events.responses.push({ url: String(p.response?.url ?? ""), status: Number(p.response?.status ?? 0) })
      } else if (msg.method === "Network.loadingFailed") {
        events.failures.push({ url: String(p.requestId ?? ""), errorText: String(p.errorText ?? "") })
      } else if (msg.method === "Network.webSocketCreated") {
        events.websocketCreated += 1
      } else if (msg.method === "Runtime.exceptionThrown") {
        events.exceptions.push(String(p.exceptionDetails?.exception?.description ?? p.exceptionDetails?.text ?? "exception").slice(0, 300))
      } else if (msg.method === "Runtime.consoleAPICalled" && (p.type === "error" || p.type === "assert")) {
        events.consoleErrors.push(`${p.type}: ${(p.args ?? []).map((a) => a.value ?? a.description ?? "").join(" ")}`.slice(0, 300))
      } else if (msg.method === "Log.entryAdded") {
        const entry = p.entry ?? {}
        events.logEntries.push({ level: String(entry.level ?? ""), text: String(entry.text ?? "").slice(0, 300), source: String(entry.source ?? "") })
        if (entry.level === "error") events.consoleErrors.push(`log: ${String(entry.text ?? "").slice(0, 300)}`)
      }
    })
    page = { targetId, sessionId, events, off, resetEvents }

    const pageEval = async (expression, timeoutMs = 15000) => {
      const res = await cdp.send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true, userGesture: true }, sessionId, timeoutMs)
      if (res.exceptionDetails) throw new Error("page eval: " + scrub(res.exceptionDetails.exception?.description ?? res.exceptionDetails.text ?? "exception").slice(0, 300))
      return res.result?.value
    }
    const waitExpr = async (label, expression, timeoutMs = 10000) =>
      waitUntil(label, timeoutMs, async () => {
        const value = await pageEval(expression)
        return value ? value : undefined
      }, 50)
    const setViewport = async (width, height, mobile) =>
      cdp.send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile }, sessionId)
    const setMedia = async (features) => cdp.send("Emulation.setEmulatedMedia", { features }, sessionId)
    const screenshot = async (name) => {
      const shot = await cdp.send("Page.captureScreenshot", { format: "png" }, sessionId, 20000)
      const buf = Buffer.from(shot.data, "base64")
      fs.writeFileSync(path.join(outDir, name), buf)
      const record = { file: name, bytes: buf.length, sha256: sha256(buf) }
      results.screenshots.push(record)
      return record
    }
    const navigate = async (url) => {
      const res = await cdp.send("Page.navigate", { url }, sessionId)
      if (res?.errorText) throw new Error(`navigation error: ${res.errorText}`)
      await waitUntil(`navigation ${url}`, 12000, async () => {
        const value = await pageEval("({ ready: document.readyState, href: location.href })")
        return value && value.ready === "complete" && value.href.startsWith(url.split("#")[0]) ? value : undefined
      }, 50)
      await sleep(120)
    }
    const click = async (selector) => {
      const ok = await pageEval(`(() => { const el = document.querySelector(${JSON.stringify(selector)}); if (!el) return false; el.click(); return true })()`)
      assert(ok, `click failed: ${selector}`)
    }
    const typeInto = async (selector, text) => {
      const ok = await pageEval(`(() => {
        const el = document.querySelector(${JSON.stringify(selector)});
        if (!el) return false;
        el.focus();
        const proto = el instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
        const setter = Object.getOwnPropertyDescriptor(proto, "value").set;
        setter.call(el, ${JSON.stringify(text)});
        el.dispatchEvent(new Event("input", { bubbles: true }));
        return true;
      })()`)
      assert(ok, `type failed: ${selector}`)
    }
    const selectValue = async (selector, value) => {
      const ok = await pageEval(`(() => {
        const el = document.querySelector(${JSON.stringify(selector)});
        if (!el) return false;
        el.value = ${JSON.stringify(value)};
        el.dispatchEvent(new Event("change", { bubbles: true }));
        return true;
      })()`)
      assert(ok, `select failed: ${selector}`)
    }
    const pressEscape = async () => {
      const base = { key: "Escape", code: "Escape", windowsVirtualKeyCode: 27, nativeVirtualKeyCode: 27 }
      await cdp.send("Input.dispatchKeyEvent", { type: "keyDown", ...base }, sessionId)
      await cdp.send("Input.dispatchKeyEvent", { type: "keyUp", ...base }, sessionId)
    }
    const pressTab = async () => {
      const base = { key: "Tab", code: "Tab", windowsVirtualKeyCode: 9, nativeVirtualKeyCode: 9 }
      await cdp.send("Input.dispatchKeyEvent", { type: "keyDown", ...base }, sessionId)
      await cdp.send("Input.dispatchKeyEvent", { type: "keyUp", ...base }, sessionId)
    }
    const textOf = async (selector) =>
      pageEval(`(() => { const el = document.querySelector(${JSON.stringify(selector)}); return el ? (el.textContent || "").replace(/\\s+/g, " ").trim() : "" })()`)
    const isVisible = async (selector) =>
      pageEval(`(() => { const el = document.querySelector(${JSON.stringify(selector)}); if (!el || el.hidden) return false; const cs = getComputedStyle(el); return cs.display !== "none" && cs.visibility !== "hidden" && el.getClientRects().length > 0; })()`)
    const bodyText = async () => pageEval("(document.body.innerText || document.body.textContent || '')")
    const domHas = async (needle) =>
      pageEval(`(document.documentElement.outerHTML || "").includes(${JSON.stringify(needle)})`)
    const storageSnapshot = async () =>
      pageEval(`(() => {
        const local = {}; for (let i = 0; i < localStorage.length; i++) { const key = localStorage.key(i); local[key] = localStorage.getItem(key); }
        return { local, sessionLength: sessionStorage.length, cookie: document.cookie };
      })()`)
    const requestPaths = () => stub.state.requests.map((entry) => `${entry.method} ${entry.path}`)
    const requestsSince = (startIndex) => stub.state.requests.slice(startIndex)

    await setViewport(1440, 900, false)
    await setMedia([{ name: "prefers-color-scheme", value: "light" }])

    // 1. unauthenticated state
    await navigate(`${base}/ui/`)
    await waitExpr("unauth banner", "document.querySelector('#banner') && !document.querySelector('#banner').hidden && document.querySelector('#banner').textContent.includes('Entre para pesquisar')")
    const unauth = await pageEval(`(() => ({
      banner: document.querySelector('#banner').textContent.replace(/\\s+/g, ' ').trim(),
      loginHref: document.querySelector('#banner a')?.getAttribute('href') || null,
      composerVisible: getComputedStyle(document.querySelector('#composer')).display !== 'none',
      handoffHidden: document.querySelector('#handoff-view').hidden,
      profileLabel: document.querySelector('#profile-label').textContent.trim(),
      hash: location.hash || "#/",
    }))()`)
    assert(unauth.loginHref === "/login?next=/ui/", `unauth login href: ${unauth.loginHref}`)
    assert(unauth.composerVisible && unauth.handoffHidden, "unauth composer/handoff state")
    assert(unauth.profileLabel === "Entrar", `unauth profile label: ${unauth.profileLabel}`)
    results.checks.unauth = { ...unauth, consoleErrors: events.consoleErrors.length, exceptions: events.exceptions.length }
    page.resetEvents()

    // 2. authenticated boot -> empty state
    await cdp.send("Network.setCookie", { name: "panel_session", value: "qa-session", url: base, path: "/", httpOnly: true, sameSite: "Lax" }, sessionId)
    await navigate(`${base}/ui/`)
    await waitExpr("announce test", "document.body.innerText.includes('Pesquisar ou automatizar na web') && document.querySelector('#profile-label').textContent.trim() === 'Conectar OpenCode'")
    const emptyState = await pageEval(`(() => ({
      h1: document.querySelector('#chat-title').textContent.trim(),
      hint: document.querySelector('#chat-hint').textContent.trim(),
      suggestions: [...document.querySelectorAll('#suggestions button')].map((b) => b.textContent.trim()),
      recentsHidden: document.querySelector('#recents').hidden,
      badgeHidden: document.querySelector('#handoff-badge').hidden,
      handoffHidden: document.querySelector('#handoff-view').hidden,
      chatVisible: !document.querySelector('#chat-view').hidden,
      dialogOpen: !!document.querySelector('dialog[open]'),
      cookie: document.cookie,
      profileLabel: document.querySelector('#profile-label').textContent.trim(),
    }))()`)
    assert(emptyState.chatVisible && emptyState.handoffHidden, "chat default / handoff hidden")
    assert(emptyState.badgeHidden && emptyState.recentsHidden && !emptyState.dialogOpen, "initial hidden states")
    assert(emptyState.suggestions.length === 3, `suggestions: ${emptyState.suggestions.length}`)
    assert(emptyState.cookie === "", "httpOnly cookie should not be readable from document.cookie")
    results.checks.empty = emptyState
    const storage0 = await storageSnapshot()
    assert(Object.keys(storage0.local).length === 0 && storage0.sessionLength === 0, `initial storage not empty: ${JSON.stringify(storage0)}`)
    await screenshot("desktop-light-empty.png")

    // 3. submit without key -> key dialog -> auto-submit
    const goal1 = "Comparar preços de 5 fornecedores de GPU"
    const reqBeforeKey = stub.state.requests.length
    await typeInto("#goal", goal1)
    await selectValue("#parallelism", "5")
    await waitExpr("parallelism hint", "document.querySelector('#parallelism-hint') && !document.querySelector('#parallelism-hint').hidden && document.querySelector('#parallelism-hint').textContent.includes('Até 4')")
    await click("#send")
    await waitExpr("key dialog open", "document.querySelector('#key-dialog').open && document.activeElement && document.activeElement.id === 'api-key'")
    const keyDialogState = await pageEval(`(() => {
      const input = document.querySelector('#api-key');
      return {
        title: document.querySelector('#key-title').textContent.trim(),
        type: input.type,
        autocomplete: input.getAttribute('autocomplete'),
        spellcheck: input.getAttribute('spellcheck'),
        value: input.value,
        goalPreserved: document.querySelector('#goal').value,
        focusId: document.activeElement ? document.activeElement.id : null,
        revealButtons: [...document.querySelectorAll('#key-dialog button')].filter((b) => /reveal|mostrar/i.test(b.textContent || '')).length,
      };
    })()`)
    assert(keyDialogState.title === "Conectar chave OpenCode", `key dialog title: ${keyDialogState.title}`)
    assert(keyDialogState.type === "password" && keyDialogState.autocomplete === "off" && keyDialogState.value === "", "key input security attrs")
    assert(keyDialogState.goalPreserved === goal1, "goal must be preserved in key dialog")
    assert(keyDialogState.revealButtons === 0, "no reveal control allowed")
    const requestsBeforeSave = stub.state.requests.length
    assert(!stub.state.requests.slice(0, requestsBeforeSave).some((entry) => entry.method === "POST" && entry.path === "/api/rowser/chats"), "no chat before key save")
    await screenshot("desktop-light-key-dialog.png")
    await typeInto("#api-key", QA_KEY)
    await click("#key-submit")
    await waitExpr("chat created after key save", "document.querySelectorAll('#thread .turn-user').length === 1 && document.querySelectorAll('#thread .agent-row').length === 3 && location.hash.startsWith('#/chat/')", 12000)
    await waitExpr("key dialog closed", "!document.querySelector('#key-dialog').open")
    const keyRequests = requestsSince(0).filter((entry) => entry.path === "/api/rowser/key")
    assert(keyRequests.length === 1, `key requests: ${keyRequests.length}`)
    assert(keyRequests[0].requestedWith === "panel" && keyRequests[0].csrf === "match" && keyRequests[0].contentType.startsWith("application/json"), `key mutation headers: ${JSON.stringify(keyRequests[0])}`)
    assert(keyRequests[0].hasKeyField && !keyRequests[0].hasAuthHeader, "key body/header shape")
    assert(!(await domHas(QA_KEY)), "key must never appear in the DOM")
    const storage1 = await storageSnapshot()
    assert(storage1.local["rowser.parallelism"] === "5", `parallelism preference missing: ${JSON.stringify(storage1.local)}`)
    assert(!JSON.stringify(storage1).includes(QA_KEY), "key must never appear in storage")
    assert(storage1.cookie === "" && storage1.sessionLength === 0, "no extra cookies/session storage")
    const chatOrder = stub.state.requests.filter((entry) => entry.path === "/api/rowser/key" || (entry.method === "POST" && entry.path === "/api/rowser/chats")).map((entry) => entry.path)
    assert(chatOrder[0] === "/api/rowser/key" && chatOrder[1] === "/api/rowser/chats", `key/chat order: ${JSON.stringify(chatOrder)}`)
    const textAfterCreate = await pageEval("document.querySelector('#thread .turn-user .turn-text').textContent.trim()")
    assert(textAfterCreate === goal1, `thread goal: ${textAfterCreate}`)
    assert((await pageEval("document.querySelector('#goal').value")) === "", "textarea cleared after submit")

    // 4. running state + agent rows + inline handoff cards
    await waitExpr("agent rows rendered", "document.querySelectorAll('#thread .agent-row').length === 3 && document.querySelectorAll('.inline-handoff').length === 2")
    const runningState = await pageEval(`(() => {
      const rows = [...document.querySelectorAll('#thread .agent-row')].map((row) => ({
        id: row.getAttribute('data-agent-id'), state: row.getAttribute('data-state'),
        status: row.querySelector('.agent-status').textContent.trim(),
        origin: row.querySelector('.agent-origin').hidden ? '' : row.querySelector('.agent-origin').textContent.trim(),
        retryVisible: row.querySelector('[data-action="retry-agent"]') ? !row.querySelector('[data-action="retry-agent"]').hidden : false,
        handoffLinkVisible: row.querySelector('a[href="#/handoff"]') ? !row.querySelector('a[href="#/handoff"]').hidden : false,
      }));
      return {
        rows,
        summary: document.querySelector('.run-summary').textContent.trim(),
        stopVisible: !document.querySelector('[data-action="stop-chat"]').hidden,
        stopDisabled: document.querySelector('[data-action="stop-chat"]').disabled,
        inline: [...document.querySelectorAll('.inline-handoff')].map((el) => el.textContent.replace(/\\s+/g, ' ').trim()),
        badge: document.querySelector('#handoff-badge').hidden ? null : document.querySelector('#handoff-badge').textContent.trim(),
        badgeLabel: document.querySelector('#handoff-link').getAttribute('aria-label'),
        progressBars: document.querySelectorAll('progress, meter').length,
        bodyPercent: /\\d+\\s*%/.test(document.body.innerText || ''),
        ariaBusy: document.querySelector('.agent-rows').getAttribute('aria-busy'),
      };
    })()`)
    assert(runningState.rows.length === 3, "agent row count")
    assert(runningState.rows[0].state === "running" && runningState.rows[0].status.includes("Executando") && runningState.rows[0].status.includes("Lendo página"), `agent 1 row: ${JSON.stringify(runningState.rows[0])}`)
    assert(runningState.rows[1].state === "needs_human" && runningState.rows[1].status === "Precisa de você" && runningState.rows[1].handoffLinkVisible, "agent 2 needs human")
    assert(runningState.rows[2].state === "needs_human" && runningState.rows[2].handoffLinkVisible, "agent 3 needs human")
    assert(runningState.stopVisible && !runningState.stopDisabled, "stop should be reachable while running")
    assert(runningState.badge === "2" && runningState.badgeLabel === "Handoff, 2 pendentes", `handoff badge: ${runningState.badge}/${runningState.badgeLabel}`)
    assert(runningState.inline.some((t) => t.includes("aws.amazon.com pediu sua ajuda · confirmação em duas etapas")), `inline aws: ${runningState.inline}`)
    assert(runningState.inline.some((t) => t.includes("github.com pediu sua ajuda · login")), `inline github: ${runningState.inline}`)
    assert(runningState.progressBars === 0 && !runningState.bodyPercent, "no percentage/progress bars allowed")
    assert(runningState.ariaBusy === "true", "agent list aria-busy while running")
    results.checks.running = runningState
    await screenshot("desktop-light-chat-running.png")

    // disclosure
    await click('#thread .agent-row[data-agent-id="a2"] .agent-toggle')
    await waitExpr("agent detail open", "document.querySelector('#thread .agent-row[data-agent-id=\"a2\"] .agent-toggle').getAttribute('aria-expanded') === 'true' && !document.querySelector('#thread .agent-row[data-agent-id=\"a2\"] .agent-detail').hidden")
    const detailText = await textOf('#thread .agent-row[data-agent-id="a2"] .agent-detail')
    assert(detailText.includes("Atividade") && detailText.includes("Parou na confirmação"), `agent detail: ${detailText}`)
    await click('#thread .agent-row[data-agent-id="a2"] .agent-toggle')
    await waitExpr("agent detail closed", "document.querySelector('#thread .agent-row[data-agent-id=\"a2\"] .agent-toggle').getAttribute('aria-expanded') === 'false'")

    // 5. Handoff screen, ledger-first context, waiting selection
    await click(".inline-handoff a")
    await waitExpr("handoff view", "location.hash === '#/handoff' && !document.querySelector('#handoff-view').hidden && document.querySelector('#chat-view').hidden")
    await waitExpr("handoff card", "document.querySelector('.handoff-card') && document.querySelectorAll('#handoff-list .handoff-card').length === 1")
    const handoffState = await pageEval(`(() => {
      const card = document.querySelector('.handoff-card');
      return {
        pendingTitle: [...document.querySelectorAll('.handoff-section-title')].map((el) => el.textContent.trim()),
        cardTitle: card.querySelector('h3').textContent.trim(),
        kind: card.querySelector('.handoff-kind').textContent.trim(),
        ledgerTitle: card.querySelector('.handoff-ledger-title')?.textContent.trim() || '',
        tried: card.querySelector('.handoff-tried')?.textContent.trim() || '',
        steps: [...card.querySelectorAll('.handoff-steps li')].map((li) => li.textContent.trim()),
        failedStep: card.querySelector('.handoff-step-failed')?.textContent.trim() || '',
        reason: card.querySelector('.handoff-reason').textContent.trim(),
        context: card.querySelector('.handoff-context').textContent.trim(),
        details: [...card.querySelectorAll('.handoff-detail div')].map((div) => div.textContent.trim()),
        actions: [...card.querySelectorAll('.handoff-actions button')].map((b) => ({ text: b.textContent.trim(), action: b.getAttribute('data-action'), disabled: b.disabled })),
        waiting: [...document.querySelectorAll('.handoff-waiting li')].map((li) => li.textContent.replace(/\\s+/g, ' ').trim()),
        runningIndicatorVisible: !document.querySelector('#running-indicator').hidden,
        runningIndicatorLabel: document.querySelector('#running-indicator').getAttribute('aria-label'),
        runningIndicatorHref: document.querySelector('#running-indicator').getAttribute('href'),
      };
    })()`)
    assert(handoffState.cardTitle === "aws.amazon.com · Agente 2", `handoff card title: ${handoffState.cardTitle}`)
    assert(handoffState.kind === "confirmação em duas etapas", `kind: ${handoffState.kind}`)
    assert(handoffState.tried.includes("Tentou concluir o login"), "ledger what_agent_tried")
    assert(handoffState.steps.length === 2 && handoffState.steps[0].includes("Abriu a página de login"), "ledger steps_done")
    assert(handoffState.failedStep.includes("Código de verificação"), "ledger step_failed kept visible")
    assert(handoffState.reason === "O site pediu confirmação em duas etapas.", `reason: ${handoffState.reason}`)
    assert(handoffState.details.some((d) => d.includes("Última atividade") && d.includes("Parou na confirmação")), "handoff activity")
    assert(handoffState.details.some((d) => d.includes("Expira em")), "handoff expires_at when real")
    assert(handoffState.actions.some((a) => a.action === "handoff-take" && a.text === "Assumir"), "take action")
    assert(handoffState.actions.some((a) => a.action === "handoff-return" && a.text === "Devolver ao agente"), "return action")
    assert(handoffState.actions.some((a) => a.action === "handoff-decline" && a.text === "Recusar"), "decline action")
    assert(handoffState.waiting.length === 1 && handoffState.waiting[0].includes("github.com"), `waiting row: ${JSON.stringify(handoffState.waiting)}`)
    assert(handoffState.runningIndicatorVisible, "header running indicator must show on Handoff while run continues")
    assert(handoffState.runningIndicatorLabel === "Pesquisa em andamento. Voltar para a pesquisa", `running indicator label: ${handoffState.runningIndicatorLabel}`)
    assert((handoffState.runningIndicatorHref || "").startsWith("#/chat/chat_qa_1"), `running indicator href: ${handoffState.runningIndicatorHref}`)
    results.checks.handoff = handoffState
    await screenshot("desktop-light-handoff.png")

    // waiting selection: view github then back to aws
    await click('#handoff-list [data-action="select-handoff"]')
    await waitExpr("select waiting handoff", "document.querySelector('.handoff-card h3').textContent.includes('github.com')")
    await waitExpr("aws now waiting", "[...document.querySelectorAll('#handoff-list [data-action=\"select-handoff\"]')].length === 1")
    await click('#handoff-list [data-action="select-handoff"]')
    await waitExpr("select aws handoff again", "document.querySelector('.handoff-card h3').textContent.includes('aws.amazon.com')")

    // 6. take -> takeover banner + suppression + multiple pending
    await pageEval("window.__opened = []; window.open = function () { window.__opened.push([...arguments]); return null; }; true")
    const beforeTake = stub.state.requests.length
    await click('#handoff-list [data-action="handoff-take"]')
    await waitExpr("take request + banner", "document.querySelector('#takeover-banner') && !document.querySelector('#takeover-banner').hidden && document.querySelector('#takeover-banner').textContent.includes('Você está no controle')")
    await waitExpr("take posted", "location.hash === '#/handoff'")
    await waitUntil("take API", 5000, async () => (stub.state.requests.slice(beforeTake).some((entry) => entry.method === "POST" && entry.path === "/api/rowser/handoffs/ho_1/take") ? true : undefined), 50)
    const takenState = await pageEval(`(() => ({
      opened: window.__opened,
      banner: document.querySelector('#takeover-banner').textContent.replace(/\\s+/g, ' ').trim(),
      notice: document.querySelector('#handoff-list .notice')?.textContent.replace(/\\s+/g, ' ').trim() || '',
      badge: document.querySelector('#handoff-badge').hidden ? null : document.querySelector('#handoff-badge').textContent.trim(),
      pendingCards: document.querySelectorAll('#handoff-list .handoff-card').length,
      cardTitle: document.querySelector('.handoff-card h3')?.textContent.trim() || '',
      recent: [...document.querySelectorAll('#handoff-list .handoff-waiting li')].map((li) => li.textContent.replace(/\\s+/g, ' ').trim()),
      headings: [...document.querySelectorAll('.handoff-section-title')].map((el) => el.textContent.trim()),
    }))()`)
    assert(takenState.opened.length === 1 && takenState.opened[0][0] === "/", `take must open browser at /: ${JSON.stringify(takenState.opened)}`)
    assert(takenState.banner.includes("Você está no controle") && takenState.banner.includes("aws.amazon.com") && takenState.banner.includes("Agente 2"), `takeover banner: ${takenState.banner}`)
    assert(takenState.banner.includes("Devolver ao agente"), "takeover banner needs return action")
    assert(takenState.notice.includes("Você assumiu esta aba."), `take notice: ${takenState.notice}`)
    assert(takenState.badge === "1", `badge after take: ${takenState.badge}`)
    assert(takenState.cardTitle === "github.com · Agente 3", `next pending card: ${takenState.cardTitle}`)
    results.checks.taken = takenState
    await screenshot("desktop-light-handoff-taken.png")

    // chat suppression while taken
    await click("#back-to-chat")
    await waitExpr("back to chat", "!document.querySelector('#chat-view').hidden && location.hash.startsWith('#/chat/')")
    await waitExpr("taken row suppression", "document.querySelector('#thread .agent-row[data-agent-id=\"a2\"]').getAttribute('data-state') === 'taken'")
    const takenRow = await pageEval(`(() => {
      const row = document.querySelector('#thread .agent-row[data-agent-id="a2"]');
      return {
        state: row.getAttribute('data-state'),
        status: row.querySelector('.agent-status').textContent.trim(),
        bannerVisible: !document.querySelector('#takeover-banner').hidden,
        bannerText: document.querySelector('#takeover-banner').textContent.replace(/\\s+/g, ' ').trim(),
      };
    })()`)
    assert(takenRow.status.includes("Você está no controle") && !takenRow.status.includes("Parou na confirmação"), `taken row status: ${takenRow.status}`)
    assert(takenRow.bannerVisible && takenRow.bannerText.includes("Você está no controle"), "takeover banner persists on chat screen")
    await click('#thread .agent-row[data-agent-id="a2"] .agent-toggle')
    const takenDetail = await textOf('#thread .agent-row[data-agent-id="a2"] .agent-detail')
    assert(takenDetail.includes("Atividade e captura pausadas"), `taken detail: ${takenDetail}`)
    assert(!takenDetail.includes("Parou na confirmação"), "taken agent activity must be suppressed")
    results.checks.takenRow = { ...takenRow, detail: takenDetail }
    await screenshot("desktop-light-takeover-chat.png")

    // 7. return from takeover banner, then return remaining pending handoff
    const beforeReturn1 = stub.state.requests.length
    await click('#takeover-banner [data-action="handoff-return"]')
    await waitUntil("return takeover API", 5000, async () => (stub.state.requests.slice(beforeReturn1).some((entry) => entry.method === "POST" && entry.path === "/api/rowser/handoffs/ho_1/return") ? true : undefined), 50)
    await waitExpr("takeover banner hidden", "document.querySelector('#takeover-banner').hidden")
    await waitExpr("a2 resumed", "document.querySelector('#thread .agent-row[data-agent-id=\"a2\"]').getAttribute('data-state') === 'running'")
    assert((await pageEval("document.querySelector('#live').textContent.trim()")) === "Devolvido ao agente.", "live region announces return")
    const pendingAfterReturn = await pageEval("document.querySelector('#handoff-badge').hidden ? null : document.querySelector('#handoff-badge').textContent.trim()")
    assert(pendingAfterReturn === "1", `badge after takeover return: ${pendingAfterReturn}`)

    await click('#handoff-link')
    await waitExpr("handoff view again", "location.hash === '#/handoff' && !document.querySelector('#handoff-view').hidden")
    await waitExpr("github handoff card", "document.querySelector('.handoff-card h3') && document.querySelector('.handoff-card h3').textContent.includes('github.com')")
    const beforeReturn2 = stub.state.requests.length
    await click('#handoff-list [data-action="handoff-return"]')
    await waitUntil("return pending API", 5000, async () => (stub.state.requests.slice(beforeReturn2).some((entry) => entry.method === "POST" && entry.path === "/api/rowser/handoffs/ho_2/return") ? true : undefined), 50)
    await waitExpr("handoff empty", "document.body.innerText.includes('Nada aguardando você.') && document.querySelectorAll('#handoff-list .handoff-card').length === 0")
    const emptyHandoff = await pageEval(`(() => ({
      empty: document.querySelector('.handoff-empty')?.textContent.replace(/\\s+/g, ' ').trim() || '',
      emptyLink: document.querySelector('.handoff-empty a')?.getAttribute('href') || '',
      badgeHidden: document.querySelector('#handoff-badge').hidden,
      recentStates: [...document.querySelectorAll('#handoff-list .handoff-state')].map((el) => el.textContent.trim()),
    }))()`)
    assert(emptyHandoff.empty.includes("Nada aguardando você.") && emptyHandoff.empty.includes("Voltar para Pesquisa"), `handoff empty: ${emptyHandoff.empty}`)
    assert(emptyHandoff.emptyLink === "#/", `empty back link: ${emptyHandoff.emptyLink}`)
    assert(emptyHandoff.badgeHidden, "badge hidden at zero")
    assert(emptyHandoff.recentStates.includes("Devolvido ao agente"), `recent handoff states: ${JSON.stringify(emptyHandoff.recentStates)}`)
    results.checks.handoffEmpty = emptyHandoff

    // 8. done answer with sources and claim-level citations
    await waitUntil("chat finalized", 8000, async () => {
      const done = await pageEval("(() => { const r = document.querySelector('#running-indicator'); return r ? r.hidden : false })()")
      return done ? true : undefined
    }, 100)
    await click("#back-to-chat")
    await waitExpr("done answer visible", "location.hash.startsWith('#/chat/') && document.querySelector('.answer-block') && !document.querySelector('.answer-block').hidden && document.querySelector('.answer-text') && document.querySelector('.answer-text').textContent.includes('Comparação consolidada')", 8000)
    const doneState = await pageEval(`(() => {
      const answer = document.querySelector('.answer-text');
      return {
        summary: document.querySelector('.turn-assistant .run-summary').textContent.trim(),
        sourcesTitle: document.querySelector('.answer-sources h3')?.textContent.trim() || '',
        sourceChips: [...document.querySelectorAll('.source-chip')].map((a) => ({ text: a.textContent.replace(/\\s+/g, ' ').trim(), href: a.getAttribute('href'), target: a.getAttribute('target'), rel: a.getAttribute('rel') })),
        citeLinks: [...document.querySelectorAll('.answer-text a.cite')].map((a) => ({ text: a.textContent.trim(), href: a.getAttribute('href'), rel: a.getAttribute('rel') })),
        markdownLinks: [...document.querySelectorAll('.answer-text a:not(.cite)')].map((a) => ({ text: a.textContent.trim(), href: a.getAttribute('href') })),
        actions: [...document.querySelectorAll('.answer-actions button')].map((b) => b.textContent.trim()),
        followups: [...document.querySelectorAll('.followups button')].map((b) => b.textContent.trim()),
        placeholder: document.querySelector('#goal').getAttribute('placeholder'),
        agentStates: [...document.querySelectorAll('#thread .agent-row')].map((row) => row.getAttribute('data-state')),
      };
    })()`)
    assert(doneState.sourcesTitle === "Fontes (2)", `sources title: ${doneState.sourcesTitle}`)
    assert(doneState.sourceChips.length === 2, `source chips: ${doneState.sourceChips.length}`)
    assert(doneState.sourceChips[0].text.includes("[1]") && doneState.sourceChips[0].text.includes("example.com"), `source chip 1: ${JSON.stringify(doneState.sourceChips[0])}`)
    assert(doneState.sourceChips[0].href === "https://example.com/price" && doneState.sourceChips[0].rel === "noopener noreferrer", "source chip 1 link safety")
    assert(doneState.sourceChips[1].href === "https://docs.example.org/guide" && doneState.sourceChips[1].text.includes("[2]"), "source chip 2")
    assert(doneState.citeLinks.length === 2, `claim citations: ${JSON.stringify(doneState.citeLinks)}`)
    assert(doneState.citeLinks[0].text === "[1]" && doneState.citeLinks[0].href === "https://example.com/price" && doneState.citeLinks[0].rel === "noopener noreferrer", "citation [1]")
    assert(doneState.citeLinks[1].text === "[2]" && doneState.citeLinks[1].href === "https://docs.example.org/guide", "citation [2]")
    assert(doneState.markdownLinks.some((link) => link.href === "https://docs.example.org/guide" && link.text === "docs oficiais"), `markdown link: ${JSON.stringify(doneState.markdownLinks)}`)
    assert(doneState.actions.includes("Copiar") && doneState.actions.includes("Exportar .md") && doneState.actions.includes("Nova pesquisa"), `answer actions: ${JSON.stringify(doneState.actions)}`)
    assert(doneState.followups.length === 3, `follow-ups: ${JSON.stringify(doneState.followups)}`)
    assert(doneState.placeholder.includes("Pergunte algo sobre este resultado"), `follow-up placeholder: ${doneState.placeholder}`)
    assert(doneState.agentStates.every((s) => s === "done"), `agent states done: ${JSON.stringify(doneState.agentStates)}`)
    results.checks.done = doneState
    await screenshot("desktop-light-done.png")

    // follow-up chips prefill only
    const beforePrefill = stub.state.requests.length
    await click(".followups button")
    await waitExpr("followup prefilled", `document.querySelector('#goal').value === ${JSON.stringify(doneState.followups[0])}`)
    await sleep(150)
    assert(stub.state.requests.slice(beforePrefill).filter((entry) => entry.method === "POST" && entry.path === "/api/rowser/chats").length === 0, "follow-up chip must not send")

    // new research resets to empty state
    await click('.answer-actions [data-action="new-research"]')
    await waitExpr("new research empty", "document.querySelectorAll('#thread .turn').length === 0 && !document.querySelector('#chat-title').classList.contains('has-thread') && location.hash === '#/'")
    assert(!(await pageEval("document.querySelector('#chat-view').classList.contains('has-thread')")), "has-thread should clear")

    // 9. second chat: retry failed agent + stop preserves partial state
    await typeInto("#goal", "Pesquisa para interromper")
    await selectValue("#parallelism", "3")
    await click("#send")
    await waitExpr("second chat running", "document.querySelectorAll('#thread .turn-user').length === 1 && document.querySelectorAll('#thread .agent-row').length === 3 && location.hash.startsWith('#/chat/')", 10000)
    await waitExpr("failed agent retry button", "document.querySelector('#thread .agent-row[data-agent-id=\"a2\"] [data-action=\"retry-agent\"]') && !document.querySelector('#thread .agent-row[data-agent-id=\"a2\"] [data-action=\"retry-agent\"]').hidden")
    const retryLabel = await pageEval("document.querySelector('#thread .agent-row[data-agent-id=\"a2\"] [data-action=\"retry-agent\"]').getAttribute('aria-label')")
    assert(retryLabel === "Tentar de novo o agente 2", `retry aria-label: ${retryLabel}`)
    const beforeRetry = stub.state.requests.length
    await click('#thread .agent-row[data-agent-id="a2"] [data-action="retry-agent"]')
    await waitUntil("retry API", 5000, async () => (stub.state.requests.slice(beforeRetry).some((entry) => entry.method === "POST" && entry.path.includes("/agents/a2/retry")) ? true : undefined), 50)
    await waitExpr("agent 2 resumed", "document.querySelector('#thread .agent-row[data-agent-id=\"a2\"]').getAttribute('data-state') === 'running'")
    const beforeStop = stub.state.requests.length
    await click('#thread [data-action="stop-chat"]')
    await waitUntil("stop API", 5000, async () => (stub.state.requests.slice(beforeStop).some((entry) => entry.method === "POST" && entry.path === "/api/rowser/chats/chat_qa_2/stop") ? true : undefined), 50)
    await waitExpr("chat cancelled", "document.querySelector('.turn-assistant .run-summary').textContent.includes('Interrompida') && document.querySelector('#thread [data-action=\"stop-chat\"]').hidden", 8000)
    const stoppedState = await pageEval(`(() => ({
      summary: document.querySelector('.turn-assistant .run-summary').textContent.trim(),
      stopHidden: document.querySelector('#thread [data-action="stop-chat"]').hidden,
      answerNote: document.querySelector('.answer-note')?.textContent.trim() || '',
      sendDisabled: document.querySelector('#send').disabled,
    }))()`)
    assert(stoppedState.summary.includes("Interrompida") && stoppedState.stopHidden, `stopped summary: ${stoppedState.summary}`)
    assert(stoppedState.answerNote === "A pesquisa terminou sem resposta consolidada.", `partial/no answer honesty: ${stoppedState.answerNote}`)
    assert(!stoppedState.sendDisabled, "composer usable after stop")
    results.checks.stopped = stoppedState

    // 10. profile, theme, vault, dialogs, focus
    await click("#profile-button")
    await waitExpr("profile dialog open", "document.querySelector('#profile-dialog').open")
    const profileState = await pageEval(`(() => {
      const dialog = document.querySelector('#profile-dialog');
      return {
        title: dialog.querySelector('h2').textContent.trim(),
        keyStatus: document.querySelector('#profile-key-text').textContent.trim(),
        keyActions: [...document.querySelectorAll('#profile-key-actions button')].map((b) => b.textContent.trim()),
        hasKeyValue: (document.documentElement.outerHTML || '').includes(${JSON.stringify(QA_KEY)}),
        themeValues: [...document.querySelectorAll('#profile-dialog input[name="theme"]')].map((input) => input.value),
        vaultVisible: !document.querySelector('#profile-vault-row').hidden,
        session: document.querySelector('#profile-session-text').textContent.trim(),
        logoutVisible: !document.querySelector('#logout-button').hidden,
      };
    })()`)
    assert(profileState.title === "Perfil", `profile title: ${profileState.title}`)
    assert(profileState.keyStatus.includes("Conectada · atualizada em"), `profile key status: ${profileState.keyStatus}`)
    assert(profileState.keyActions.includes("Substituir") && profileState.keyActions.includes("Remover"), `profile key actions: ${JSON.stringify(profileState.keyActions)}`)
    assert(!profileState.hasKeyValue, "key must never be shown in profile dialog")
    assert(profileState.themeValues.join(",") === "system,light,dark", "theme radios")
    assert(profileState.vaultVisible && profileState.logoutVisible, "vault/logout available")
    results.checks.profile = profileState

    await click("#theme-dark")
    await waitExpr("dark theme applied", "document.documentElement.dataset.theme === 'dark' && localStorage.getItem('rowser.theme') === 'dark'")
    const markVisibility = await pageEval(`(() => ({
      light: getComputedStyle(document.querySelector('.mark-light')).display,
      dark: getComputedStyle(document.querySelector('.mark-dark')).display,
    }))()`)
    assert(markVisibility.light === "none" && markVisibility.dark !== "none", `dark mark visibility: ${JSON.stringify(markVisibility)}`)

    await click("#open-vault")
    await waitExpr("vault dialog open + list", "document.querySelector('#vault-dialog').open && document.querySelector('.vault-item') && document.querySelector('.vault-item code').textContent.trim() === 'vault://browser/example/login'")
    const vaultState = await pageEval(`(() => ({
      profileStillOpen: document.querySelector('#profile-dialog').open,
      items: [...document.querySelectorAll('.vault-item')].map((li) => li.textContent.replace(/\\s+/g, ' ').trim()),
      valueLeaked: (document.documentElement.outerHTML || '').includes(${JSON.stringify(VAULT_SENTINEL)}),
      inputs: document.querySelectorAll('#vault-dialog input, #vault-dialog textarea').length,
    }))()`)
    assert(vaultState.items.length === 1 && vaultState.items[0].includes("example · login") && vaultState.items[0].includes("https://example.com") && vaultState.items[0].includes("v2"), `vault item: ${JSON.stringify(vaultState.items)}`)
    assert(!vaultState.valueLeaked && vaultState.inputs === 0, "vault must be read-only metadata without values")
    await click('#vault-dialog [data-close-dialog="vault-dialog"]')
    await waitExpr("vault closed, profile open", "!document.querySelector('#vault-dialog').open && document.querySelector('#profile-dialog').open")
    await click('#profile-dialog [data-close-dialog="profile-dialog"]')
    await waitExpr("profile closed", "!document.querySelector('#profile-dialog').open")
    const focusAfterProfile = await waitUntil("focus returned to profile button", 2000, async () => {
      const id = await pageEval("document.activeElement ? document.activeElement.id : null")
      return id === "profile-button" ? id : undefined
    }, 30).catch(async () => await pageEval("document.activeElement ? document.activeElement.id : null"))
    assert(focusAfterProfile === "profile-button", `focus should return to profile button, got ${focusAfterProfile}`)
    results.checks.vault = vaultState

    // key replace dialog opens focused, Escape closes and restores focus
    await click("#profile-button")
    await waitExpr("profile open for replace", "document.querySelector('#profile-dialog').open")
    await click('#profile-dialog [data-dialog-action="replace-key"]')
    await waitExpr("replace key dialog", "document.querySelector('#key-dialog').open && document.querySelector('#key-title').textContent.trim() === 'Substituir chave OpenCode' && document.activeElement && document.activeElement.id === 'api-key'")
    assert((await pageEval("document.querySelector('#api-key').value")) === "", "key input must be empty on open")
    await pressEscape()
    await waitExpr("escape closes key dialog", "!document.querySelector('#key-dialog').open")
    const focusAfterKey = await waitUntil("focus returned after key dialog", 2000, async () => {
      const id = await pageEval("document.activeElement ? document.activeElement.id : null")
      return id === "profile-button" ? id : undefined
    }, 30).catch(async () => await pageEval("document.activeElement ? document.activeElement.id : null"))
    assert(focusAfterKey === "profile-button", `focus should return to trigger, got ${focusAfterKey}`)

    // reduced motion
    await setMedia([{ name: "prefers-color-scheme", value: "dark" }, { name: "prefers-reduced-motion", value: "reduce" }])
    await sleep(80)
    const reduced = await pageEval(`(() => ({
      matches: matchMedia('(prefers-reduced-motion: reduce)').matches,
      buttonTransition: getComputedStyle(document.querySelector('.profile-pill')).transitionDuration,
      chevTransition: getComputedStyle(document.querySelector('.chev') || document.body).transitionDuration,
    }))()`)
    assert(reduced.matches && reduced.buttonTransition === "0s" && reduced.chevTransition === "0s", `reduced motion: ${JSON.stringify(reduced)}`)
    await setMedia([{ name: "prefers-color-scheme", value: "dark" }])
    results.checks.reducedMotion = reduced

    // 11. screenshot variants desktop dark + mobile light/dark + 320px reflow
    await navigate(`${base}/ui/#/chat/chat_qa_1`)
    await waitExpr("dark chat restored", "document.querySelector('.answer-text') && document.querySelector('.answer-text').textContent.includes('Comparação consolidada')", 8000)
    await screenshot("desktop-dark-chat.png")
    await navigate(`${base}/ui/#/handoff`)
    await waitExpr("handoff empty dark", "document.querySelector('#handoff-view') && !document.querySelector('#handoff-view').hidden")
    await screenshot("desktop-dark-handoff.png")

    await setViewport(390, 844, true)
    await setMedia([{ name: "prefers-color-scheme", value: "light" }])
    await click("#profile-button")
    await waitExpr("profile open mobile", "document.querySelector('#profile-dialog').open")
    await click("#theme-light")
    await waitExpr("light theme applied", "document.documentElement.dataset.theme === 'light'")
    await click('#profile-dialog [data-close-dialog="profile-dialog"]')
    await waitExpr("profile closed mobile", "!document.querySelector('#profile-dialog').open")
    await navigate(`${base}/ui/#/chat/chat_qa_1`)
    await waitExpr("mobile chat restored", "document.querySelector('.answer-text') && document.querySelector('.answer-text').textContent.includes('Comparação consolidada')", 8000)
    const mobileState = await pageEval(`(() => {
      const header = document.querySelector('.app-header').getBoundingClientRect();
      const fixedBottom = [...document.querySelectorAll('body *')].filter((el) => {
        const cs = getComputedStyle(el);
        if (cs.position !== 'fixed' || el.hidden) return false;
        const rect = el.getBoundingClientRect();
        return rect.bottom > window.innerHeight - 8 && rect.height > 0 && el.id !== 'live';
      }).length;
      const pill = document.querySelector('.profile-pill');
      const pillLabel = document.querySelector('.pill-label');
      return {
        overflowX: document.documentElement.scrollWidth > window.innerWidth || document.body.scrollWidth > window.innerWidth,
        headerHeight: Math.round(header.height),
        fixedBottom,
        pillWidth: Math.round(pill.getBoundingClientRect().width),
        pillLabelClipped: pillLabel.getBoundingClientRect().width <= 2,
        stopVisible: !document.querySelector('#thread [data-action="stop-chat"]') || document.querySelector('#thread [data-action="stop-chat"]').hidden,
        buttonsWithoutType: [...document.querySelectorAll('button')].filter((b) => !b.getAttribute('type')).length,
      };
    })()`)
    assert(!mobileState.overflowX, "mobile overflowX")
    assert(mobileState.headerHeight === 48, `mobile header height: ${mobileState.headerHeight}`)
    assert(mobileState.fixedBottom === 0, "no fixed bottom nav/tab bar")
    assert(mobileState.pillLabelClipped && mobileState.pillWidth >= 44, "mobile profile pill icon+dot only")
    await screenshot("mobile-light-chat.png")
    await navigate(`${base}/ui/#/`)
    await waitExpr("mobile empty", "document.querySelector('#chat-title') && !document.querySelector('#chat-view').classList.contains('has-thread')")
    await screenshot("mobile-light-empty.png")

    await click("#profile-button")
    await waitExpr("profile open mobile dark", "document.querySelector('#profile-dialog').open")
    await click("#theme-dark")
    await waitExpr("dark theme mobile", "document.documentElement.dataset.theme === 'dark'")
    await click('#profile-dialog [data-close-dialog="profile-dialog"]')
    await waitExpr("profile closed mobile dark", "!document.querySelector('#profile-dialog').open")
    await navigate(`${base}/ui/#/handoff`)
    await waitExpr("mobile dark handoff", "document.querySelector('#handoff-view') && !document.querySelector('#handoff-view').hidden")
    await screenshot("mobile-dark-handoff.png")

    // 320px reflow no horizontal scroll
    await setViewport(320, 700, true)
    await navigate(`${base}/ui/#/chat/chat_qa_1`)
    await waitExpr("320 chat", "document.querySelector('.answer-text') && !document.querySelector('#chat-view').hidden", 8000)
    const overflow320Chat = await pageEval("({ doc: document.documentElement.scrollWidth, win: window.innerWidth, body: document.body.scrollWidth })")
    assert(overflow320Chat.doc <= overflow320Chat.win && overflow320Chat.body <= overflow320Chat.win, `320px chat overflow: ${JSON.stringify(overflow320Chat)}`)
    await navigate(`${base}/ui/#/handoff`)
    await waitExpr("320 handoff", "!document.querySelector('#handoff-view').hidden")
    const overflow320Handoff = await pageEval("({ doc: document.documentElement.scrollWidth, win: window.innerWidth, body: document.body.scrollWidth })")
    assert(overflow320Handoff.doc <= overflow320Handoff.win && overflow320Handoff.body <= overflow320Handoff.win, `320px handoff overflow: ${JSON.stringify(overflow320Handoff)}`)
    results.checks.responsive = { mobile: mobileState, overflow320Chat, overflow320Handoff }

    // 12. keyboard focus + skip link + final security/network checks
    await setViewport(1440, 900, false)
    await setMedia([{ name: "prefers-color-scheme", value: "light" }])
    await navigate(`${base}/ui/#/`)
    await waitExpr("final empty boot", "document.querySelector('#profile-label').textContent.trim() === 'OpenCode ativo'", 8000)
    // fresh document for keyboard focus order (hash navigation preserves focus otherwise)
    await cdp.send("Page.reload", { ignoreCache: true }, sessionId)
    await waitExpr("fresh boot for keyboard", "document.readyState === 'complete' && document.querySelector('#profile-label') && document.querySelector('#profile-label').textContent.trim() === 'OpenCode ativo'", 8000)
    await sleep(100)
    await pageEval("document.activeElement && document.activeElement.blur ? document.activeElement.blur() : null")
    await pressTab()
    await sleep(60)
    const focusSkip = await pageEval(`(() => {
      const el = document.activeElement; const cs = el ? getComputedStyle(el) : null;
      return { tag: el ? el.tagName : null, href: el ? el.getAttribute('href') : null, text: el ? el.textContent.trim() : null, outlineStyle: cs ? cs.outlineStyle : null, outlineWidth: cs ? cs.outlineWidth : null };
    })()`)
    assert(focusSkip.href === "#main" && focusSkip.outlineStyle === "solid" && focusSkip.outlineWidth === "3px", `skip link focus ring: ${JSON.stringify(focusSkip)}`)

    const a11yStructure = await pageEval(`(() => {
      const labelled = [...document.querySelectorAll('input, select, textarea')].every((el) => el.labels && el.labels.length > 0);
      const buttonsTyped = [...document.querySelectorAll('button')].every((b) => b.hasAttribute('type'));
      const imgsAlt = [...document.querySelectorAll('img')].every((img) => img.hasAttribute('alt'));
      const liveRegions = [...document.querySelectorAll('[role="status"][aria-live="polite"]')].length;
      const inlineStyle = document.querySelectorAll('style').length + document.querySelectorAll('[style]').length;
      const handlerAttrs = [...document.querySelectorAll('*')].filter((el) => [...el.attributes].some((attr) => /^on/i.test(attr.name))).length;
      const externalRefs = [...document.querySelectorAll('[src],[href]')].map((el) => el.getAttribute('src') || el.getAttribute('href') || '').filter((value) => /^(?:https?:)?\\/\\//i.test(value));
      const dialogs = [...document.querySelectorAll('dialog')].map((d) => d.id);
      return { labelled, buttonsTyped, imgsAlt, liveRegions, inlineStyle, handlerAttrs, externalRefs, dialogs };
    })()`)
    assert(a11yStructure.labelled && a11yStructure.buttonsTyped && a11yStructure.imgsAlt, `a11y structure: ${JSON.stringify(a11yStructure)}`)
    assert(a11yStructure.liveRegions === 1 && a11yStructure.inlineStyle === 0 && a11yStructure.handlerAttrs === 0, `a11y/live/inline: ${JSON.stringify(a11yStructure)}`)
    assert(a11yStructure.externalRefs.length === 0, `external refs: ${JSON.stringify(a11yStructure.externalRefs)}`)
    assert(a11yStructure.dialogs.join(",") === "profile-dialog,key-dialog,vault-dialog", `dialogs: ${a11yStructure.dialogs}`)

    const finalText = await bodyText()
    const forbiddenCopy = [/static preview/i, /\bpilot\b/i, /\bRaptor\b/i, /\bQ2\b/, /\bOP-5\b/, /EXAMPLE ONLY/i, /not a general release/i, /\bbearer\b/i, /operator gate/i, /agent mode/i, /\boperator\b/i]
    for (const pattern of forbiddenCopy) assert(!pattern.test(finalText), `forbidden copy visible: ${pattern}`)
    assert(!/\d+\s*%/.test(finalText), "percentage text visible")
    assert(!(await domHas(QA_KEY)) && !(await domHas(VAULT_SENTINEL)), "secret sentinels leaked into DOM")
    const storageFinal = await storageSnapshot()
    const storageKeys = Object.keys(storageFinal.local).sort()
    assert(JSON.stringify(storageKeys) === JSON.stringify(["rowser.parallelism", "rowser.theme"]), `storage allowlist: ${JSON.stringify(storageKeys)}`)
    assert(!JSON.stringify(storageFinal).includes(QA_KEY), "key leaked into storage")
    assert(storageFinal.sessionLength === 0 && storageFinal.cookie === "", "unexpected session storage/cookie")
    results.checks.security = {
      storageKeys,
      cookieEmpty: storageFinal.cookie === "",
      sessionStorageLength: storageFinal.sessionLength,
      keyInDom: false,
      vaultSentinelInDom: false,
      a11yStructure,
      focusSkip,
    }

    const requests = events.requests.map((entry) => entry.url).filter((url) => /^https?:/i.test(url))
    const outside = requests.filter((url) => !(url === `${base}/ui/` || url === `${base}/ui` || url.startsWith(`${base}/ui/`) || url.startsWith(`${base}/api/rowser/`) || url === `${base}/api/mobile/logout` || url === `${base}/favicon.ico`))
    const badAuthHeaders = events.requests.filter((entry) => entry.hasAuth)
    const badStatuses = events.responses.filter((entry) => entry.status >= 400).map((entry) => `${entry.status} ${entry.url}`)
    const unexpectedFailures = events.failures.filter((entry) => !entry.errorText.includes("ERR_ABORTED"))
    const network = {
      totalRequests: events.requests.length,
      uniquePaths: [...new Set(requests.map((url) => `${url.includes("/api/") ? url.split("?")[0] : url}`))].sort(),
      outsideSameOrigin: outside,
      badAuthHeaders: badAuthHeaders.length,
      badStatuses,
      failures: events.failures.map((entry) => entry.errorText),
      unexpectedFailures,
      websocketCreated: events.websocketCreated,
      exceptions: events.exceptions,
      consoleErrors: events.consoleErrors,
      cspViolations: events.logEntries.filter((entry) => /content security policy|refused to/i.test(entry.text)).map((entry) => entry.text),
      serverViolations: stub.state.violations,
    }
    assert(network.outsideSameOrigin.length === 0, `outside-origin requests: ${JSON.stringify(network.outsideSameOrigin)}`)
    assert(network.badAuthHeaders === 0, "page sent an Authorization/API-key header")
    assert(network.badStatuses.length === 0, `error responses during flow: ${JSON.stringify(network.badStatuses)}`)
    assert(network.unexpectedFailures.length === 0, `network failures: ${JSON.stringify(network.unexpectedFailures)}`)
    assert(network.websocketCreated === 0, "websocket created unexpectedly")
    assert(network.exceptions.length === 0, `exceptions: ${JSON.stringify(network.exceptions)}`)
    assert(network.consoleErrors.length === 0, `console errors: ${JSON.stringify(network.consoleErrors)}`)
    assert(network.cspViolations.length === 0, `CSP violations: ${JSON.stringify(network.cspViolations)}`)
    assert(network.serverViolations.length === 0, `server header violations: ${JSON.stringify(network.serverViolations)}`)
    assert(!stub.state.requests.some((entry) => entry.hasAuthHeader), "stub saw Authorization header")

    results.checks.network = network
    results.requests = stub.state.requests.map((entry) => ({
      method: entry.method,
      path: entry.path,
      requestedWith: entry.requestedWith,
      csrf: entry.csrf,
      contentType: entry.contentType,
      hasAuthHeader: entry.hasAuthHeader,
      bodyKeys: entry.bodyKeys,
    }))
    results.checks.keyFlow = {
      keyRequests: keyRequests.length,
      keyNeverInDom: true,
      keyNeverInStorage: true,
      headerCheckPassed: true,
    }
    // Server log never includes body values; verify no QA_KEY/sentinel anywhere in collected request metadata
    assert(!JSON.stringify(results.requests).includes(QA_KEY), "QA results must not contain key")

    page.off()
  } catch (error) {
    results.error = scrub(error?.stack ?? error?.message ?? String(error)).slice(0, 3000)
  } finally {
    try {
      page?.off?.()
    } catch {
      // ignore
    }
    if (cdp) {
      try {
        cdp.close()
      } catch {
        // ignore
      }
    }
    results.cleanup.chrome = chrome ? await terminateGroup(chrome.child, chrome.pgid, path.join(runRoot, "profile")) : null
    results.cleanup.chromePidsRemaining = chrome ? pidsMatching(path.join(runRoot, "profile")).length : 0
    if (chrome?.logPath && fs.existsSync(chrome.logPath)) {
      try {
        const tail = scrub(fs.readFileSync(chrome.logPath, "utf8")).split("\n").slice(-30).join("\n")
        fs.writeFileSync(path.join(outDir, "chrome.log.txt"), tail)
      } catch {
        // ignore
      }
    }
    if (server) await new Promise((resolve) => server.close(() => resolve()))
    results.cleanup.chromeGlobalAfter = countChrome()
    try {
      fs.rmSync(runRoot, { recursive: true, force: true })
    } catch {
      // ignore
    }
    results.cleanup.runRootRemoved = !fs.existsSync(runRoot)
    results.finishedAt = new Date().toISOString()
    const failures = []
    if (results.error) failures.push(`script error: ${String(results.error).split("\n")[0].slice(0, 200)}`)
    if (results.cleanup.chromePidsRemaining && results.cleanup.chromePidsRemaining > 0) failures.push("chrome processes left behind")
    if (!results.cleanup.runRootRemoved) failures.push("run root not removed")
    results.verdict = { pass: failures.length === 0, failures }
    fs.writeFileSync(path.join(outDir, "results.json"), JSON.stringify(results, null, 2) + "\n")
    console.log(`web-app-qa: ${results.verdict.pass ? "PASS" : "FAIL"} (${failures.length} failures) -> ${path.join(outDir, "results.json")}`)
    for (const failure of failures) console.log(`  FAIL: ${failure}`)
    if (!results.verdict.pass) process.exitCode = 1
  }
}

main().catch((error) => {
  console.error(scrubTop(error))
  process.exit(2)
})
