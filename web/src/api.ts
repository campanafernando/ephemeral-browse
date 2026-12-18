import { domainOf, safeHttpUrl } from "./format"
import {
  normalizeApiKey,
  normalizeCapabilities,
  normalizeLimits,
  type Agent,
  type ApiKeyStatus,
  type Chat,
  type ChatSummary,
  type Handoff,
  type MeResponse,
  type ParallelismPref,
  type Profile,
  type SourceRef,
  type VaultSecret,
} from "./state"

export interface FetchLike {
  (input: string, init?: RequestInit): Promise<Response>
}

export class ApiError extends Error {
  readonly status: number
  readonly code: string
  readonly retryable: boolean
  readonly activeChatId?: string
  readonly retryAfter?: number

  constructor(status: number, code: string, retryable: boolean, activeChatId?: string, retryAfter?: number) {
    super(code)
    this.name = "ApiError"
    this.status = status
    this.code = code
    this.retryable = retryable
    if (activeChatId) this.activeChatId = activeChatId
    if (retryAfter !== undefined) this.retryAfter = retryAfter
  }
}

export interface HandoffActionResult {
  handoff: Handoff
  browser_url?: string
  tab_id?: string | null
  agent_state?: string | null
}

export interface ApiClient {
  getMe(): Promise<MeResponse>
  saveKey(apiKey: string): Promise<{ api_key: ApiKeyStatus }>
  deleteKey(): Promise<{ api_key: ApiKeyStatus }>
  listChats(limit?: number): Promise<ChatSummary[]>
  createChat(input: { goal: string; parallelism: ParallelismPref; parent_chat_id?: string | null }): Promise<Chat>
  getChat(id: string, signal?: AbortSignal): Promise<Chat>
  stopChat(id: string): Promise<Chat>
  retryAgent(chatId: string, agentId: string): Promise<Chat>
  listHandoffs(signal?: AbortSignal): Promise<Handoff[]>
  handoffAction(id: string, action: "take" | "return" | "decline"): Promise<HandoffActionResult>
  listVault(): Promise<VaultSecret[]>
  logout(): Promise<void>
}

const isRecord = (value: unknown): value is Record<string, unknown> =>
  typeof value === "object" && value !== null && !Array.isArray(value)

const str = (value: unknown, fallback = ""): string => (typeof value === "string" ? value : fallback)
const nullableStr = (value: unknown): string | null => (typeof value === "string" ? value : null)
const intOr = (value: unknown, fallback: number): number =>
  typeof value === "number" && Number.isInteger(value) ? value : fallback

function normalizeProfile(raw: unknown): Profile {
  if (!isRecord(raw)) return { id: "perfil", label: "Operador" }
  return {
    id: str(raw.id, "perfil") || "perfil",
    label: str(raw.label, "Operador") || "Operador",
  }
}

function normalizeAgent(raw: unknown): Agent {
  const record = isRecord(raw) ? raw : {}
  return {
    id: str(record.id),
    index: intOr(record.index, 0),
    state: str(record.state, "queued") || "queued",
    origin: nullableStr(record.origin),
    activity: nullableStr(record.activity),
    result_excerpt: nullableStr(record.result_excerpt),
    error: nullableStr(record.error),
    handoff_id: nullableStr(record.handoff_id),
    started_at: nullableStr(record.started_at),
    updated_at: nullableStr(record.updated_at),
  }
}

function normalizeSource(raw: unknown): Omit<SourceRef, "id"> & { id: string } | null {
  if (typeof raw === "string") {
    const url = safeHttpUrl(raw)
    if (!url) return null
    return { id: "", url, title: "", domain: domainOf(url) }
  }
  if (!isRecord(raw)) return null
  const url = safeHttpUrl(typeof raw.url === "string" ? raw.url : null)
  if (!url) return null
  const idRaw = raw.id
  const id =
    typeof idRaw === "string" && idRaw
      ? idRaw
      : typeof idRaw === "number" && Number.isFinite(idRaw)
        ? String(idRaw)
        : ""
  return {
    id,
    url,
    title: str(raw.title),
    domain: str(raw.domain) || domainOf(url),
  }
}

function normalizeChat(raw: unknown): Chat {
  if (!isRecord(raw) || typeof raw.id !== "string" || !raw.id) {
    throw new ApiError(502, "invalid_response", true)
  }
  const agents = Array.isArray(raw.agents) ? raw.agents.map(normalizeAgent) : []
  const sourcesRaw = Array.isArray(raw.sources) ? raw.sources : []
  const sources: SourceRef[] = []
  const seen = new Set<string>()
  for (const item of sourcesRaw) {
    if (sources.length >= 20) break
    const source = normalizeSource(item)
    if (!source || seen.has(source.url)) continue
    seen.add(source.url)
    sources.push(source)
  }
  sources.forEach((source, index) => {
    if (!source.id) source.id = String(index + 1)
  })
  return {
    id: raw.id,
    parent_chat_id: nullableStr(raw.parent_chat_id),
    goal: str(raw.goal),
    status: str(raw.status, "running") || "running",
    seq: intOr(raw.seq, 0),
    parallelism_requested: intOr(raw.parallelism_requested, 0),
    parallelism_active: intOr(raw.parallelism_active, 0),
    queued: intOr(raw.queued, 0),
    created_at: nullableStr(raw.created_at),
    updated_at: nullableStr(raw.updated_at),
    cancel_requested: raw.cancel_requested === true,
    answer: nullableStr(raw.answer),
    sources,
    summary_state: str(raw.summary_state, "pending") || "pending",
    agents,
  }
}

function normalizeChatSummary(raw: unknown): ChatSummary | null {
  if (!isRecord(raw) || typeof raw.id !== "string" || !raw.id) return null
  const counts = isRecord(raw.agent_counts) ? raw.agent_counts : {}
  return {
    id: raw.id,
    goal: str(raw.goal),
    status: str(raw.status, "running") || "running",
    created_at: nullableStr(raw.created_at),
    agent_counts: {
      total: intOr(counts.total, 0),
      done: intOr(counts.done, 0),
      failed: intOr(counts.failed, 0),
      needs_human: intOr(counts.needs_human, 0),
    },
  }
}

function stepText(raw: unknown): string | null {
  if (typeof raw === "string") return raw.trim() ? raw : null
  if (isRecord(raw)) {
    const label = typeof raw.label === "string" ? raw.label : typeof raw.text === "string" ? raw.text : typeof raw.step === "string" ? raw.step : ""
    return label.trim() ? label : null
  }
  return null
}

function normalizeHandoff(raw: unknown): Handoff | null {
  if (!isRecord(raw) || typeof raw.id !== "string" || !raw.id) return null
  const actions = Array.isArray(raw.actions)
    ? raw.actions.filter((item): item is string => typeof item === "string")
    : []
  const stepsDoneRaw = Array.isArray(raw.steps_done)
    ? raw.steps_done
    : typeof raw.steps_done === "string" && raw.steps_done.trim()
      ? [raw.steps_done]
      : []
  const stepsDone = stepsDoneRaw
    .map(stepText)
    .filter((item): item is string => item !== null)
    .slice(0, 40)
  const stepsCountRaw =
    typeof raw.steps_done_count === "number" && Number.isInteger(raw.steps_done_count)
      ? raw.steps_done_count
      : typeof raw.steps_done === "number" && Number.isInteger(raw.steps_done)
        ? raw.steps_done
        : stepsDone.length
  const stepsDoneCount = stepsCountRaw > 0 ? Math.min(stepsCountRaw, 10000) : 0
  return {
    id: raw.id,
    chat_id: str(raw.chat_id),
    agent_id: str(raw.agent_id),
    agent_index: typeof raw.agent_index === "number" && Number.isInteger(raw.agent_index) ? raw.agent_index : null,
    kind: str(raw.kind, "generic") || "generic",
    origin: nullableStr(raw.origin),
    reason: nullableStr(raw.reason),
    activity: nullableStr(raw.activity),
    steps_done: stepsDone,
    steps_done_count: stepsDoneCount,
    step_failed: stepText(raw.step_failed),
    what_agent_tried: nullableStr(raw.what_agent_tried),
    state: str(raw.state, "pending") || "pending",
    reported_at: nullableStr(raw.reported_at),
    acknowledged_at: nullableStr(raw.acknowledged_at) ?? nullableStr(raw.acked_at),
    expires_at: nullableStr(raw.expires_at),
    actions,
  }
}

function normalizeVaultSecret(raw: unknown): VaultSecret | null {
  if (!isRecord(raw) || typeof raw.ref !== "string" || !raw.ref) return null
  return {
    ref: raw.ref,
    service: str(raw.service),
    field: str(raw.field),
    origin: str(raw.origin),
    updated_at: str(raw.updated_at),
    version: typeof raw.version === "number" && Number.isInteger(raw.version) ? raw.version : null,
  }
}

function normalizeMe(payload: Record<string, unknown>): MeResponse {
  const profile = normalizeProfile(payload.profile)
  const activeChatId = typeof payload.active_chat_id === "string" && payload.active_chat_id ? payload.active_chat_id : null
  const result: MeResponse = {
    ok: true,
    profile,
    api_key: normalizeApiKey(payload.api_key),
    csrf_token: str(payload.csrf_token),
    limits: normalizeLimits(payload.limits),
    capabilities: normalizeCapabilities(payload.capabilities),
    active_chat_id: activeChatId,
  }
  if (typeof payload.version === "string") result.version = payload.version
  return result
}

interface RequestOptions {
  body?: unknown
  signal?: AbortSignal
  mutation?: boolean
  retryOnCsrf?: boolean
  parse?: (payload: Record<string, unknown>) => unknown
}

export function createApi(options: { fetchImpl?: FetchLike; base?: string } = {}): ApiClient {
  const fetchImpl: FetchLike = options.fetchImpl ?? ((input, init) => globalThis.fetch(input, init))
  const base = options.base ?? ""
  let csrf: string | null = null

  const isAbort = (error: unknown, signal?: AbortSignal): boolean => {
    if (signal?.aborted) return true
    return error instanceof Error && (error.name === "AbortError" || error.message === "Aborted")
  }

  async function request<T>(method: string, path: string, opts: RequestOptions = {}): Promise<T> {
    const mutation = opts.mutation ?? method !== "GET"
    const headers: Record<string, string> = { Accept: "application/json" }
    if (mutation) {
      headers["X-Requested-With"] = "panel"
      headers["X-CSRF-Token"] = csrf ?? ""
      headers["Content-Type"] = "application/json"
    }
    const init: RequestInit = {
      method,
      credentials: "same-origin",
      cache: "no-store",
      headers,
    }
    if (opts.signal) init.signal = opts.signal
    if (mutation) {
      if (opts.body !== undefined && opts.body !== null) init.body = JSON.stringify(opts.body)
      else if (method === "POST") init.body = "{}"
    }

    let response: Response
    try {
      response = await fetchImpl(base + path, init)
    } catch (error) {
      if (isAbort(error, opts.signal)) throw new ApiError(0, "aborted", false)
      throw new ApiError(0, "network", true)
    }

    let text = ""
    try {
      text = await response.text()
    } catch {
      text = ""
    }
    let payload: Record<string, unknown> = {}
    if (text) {
      try {
        const parsed: unknown = JSON.parse(text)
        if (isRecord(parsed)) payload = parsed
      } catch {
        payload = {}
      }
    }

    if (!response.ok) {
      const errorRecord = isRecord(payload.error) ? payload.error : {}
      const code = typeof errorRecord.code === "string" && errorRecord.code
        ? errorRecord.code
        : response.status === 401
          ? "unauthorized"
          : `http_${response.status}`
      const retryable = typeof errorRecord.retryable === "boolean"
        ? errorRecord.retryable
        : response.status >= 500 || response.status === 429
      const activeChatId = typeof errorRecord.active_chat_id === "string"
        ? errorRecord.active_chat_id
        : typeof payload.active_chat_id === "string"
          ? payload.active_chat_id
          : undefined
      const retryAfterRaw = response.headers.get("Retry-After")
      const retryAfter = retryAfterRaw && /^\d+$/.test(retryAfterRaw.trim()) ? Number(retryAfterRaw.trim()) : undefined

      if (response.status === 403 && code === "csrf_invalid" && mutation && (opts.retryOnCsrf ?? true)) {
        try {
          await getMe()
        } catch (refreshError) {
          if (refreshError instanceof ApiError && refreshError.status === 401) throw refreshError
          throw new ApiError(response.status, code, retryable, activeChatId, retryAfter)
        }
        return request<T>(method, path, { ...opts, retryOnCsrf: false })
      }
      throw new ApiError(response.status, code, retryable, activeChatId, retryAfter)
    }

    if (payload.ok !== true) throw new ApiError(502, "invalid_response", true)
    return (opts.parse ? opts.parse(payload) : payload) as T
  }

  async function getMe(): Promise<MeResponse> {
    const me = await request<MeResponse>("GET", "/api/rowser/me", {
      mutation: false,
      parse: normalizeMe,
    })
    csrf = me.csrf_token || null
    return me
  }

  return {
    getMe,

    async saveKey(apiKey: string): Promise<{ api_key: ApiKeyStatus }> {
      return request("POST", "/api/rowser/key", {
        body: { api_key: apiKey },
        parse: (payload) => ({ api_key: normalizeApiKey(payload.api_key) }),
      })
    },

    async deleteKey(): Promise<{ api_key: ApiKeyStatus }> {
      return request("DELETE", "/api/rowser/key", {
        parse: (payload) => ({ api_key: normalizeApiKey(payload.api_key) }),
      })
    },

    async listChats(limit = 20): Promise<ChatSummary[]> {
      return request("GET", `/api/rowser/chats?limit=${encodeURIComponent(String(limit))}`, {
        mutation: false,
        parse: (payload) => {
          const raw = Array.isArray(payload.chats) ? payload.chats : []
          return raw.map(normalizeChatSummary).filter((item): item is ChatSummary => item !== null)
        },
      })
    },

    async createChat(input): Promise<Chat> {
      return request("POST", "/api/rowser/chats", {
        body: {
          goal: input.goal,
          parallelism: input.parallelism,
          parent_chat_id: input.parent_chat_id ?? null,
        },
        parse: (payload) => normalizeChat(payload.chat),
      })
    },

    async getChat(id: string, signal?: AbortSignal): Promise<Chat> {
      return request("GET", `/api/rowser/chats/${encodeURIComponent(id)}`, {
        mutation: false,
        ...(signal ? { signal } : {}),
        parse: (payload) => normalizeChat(payload.chat),
      })
    },

    async stopChat(id: string): Promise<Chat> {
      return request("POST", `/api/rowser/chats/${encodeURIComponent(id)}/stop`, {
        parse: (payload) => normalizeChat(payload.chat),
      })
    },

    async retryAgent(chatId: string, agentId: string): Promise<Chat> {
      return request(
        "POST",
        `/api/rowser/chats/${encodeURIComponent(chatId)}/agents/${encodeURIComponent(agentId)}/retry`,
        { parse: (payload) => normalizeChat(payload.chat) },
      )
    },

    async listHandoffs(signal?: AbortSignal): Promise<Handoff[]> {
      return request("GET", "/api/rowser/handoffs", {
        mutation: false,
        ...(signal ? { signal } : {}),
        parse: (payload) => {
          const raw = Array.isArray(payload.handoffs) ? payload.handoffs : []
          return raw.map(normalizeHandoff).filter((item): item is Handoff => item !== null)
        },
      })
    },

    async handoffAction(id: string, action: "take" | "return" | "decline"): Promise<HandoffActionResult> {
      return request("POST", `/api/rowser/handoffs/${encodeURIComponent(id)}/${action}`, {
        parse: (payload) => {
          const handoff = normalizeHandoff(payload.handoff)
          if (!handoff) throw new ApiError(502, "invalid_response", true)
          const result: HandoffActionResult = { handoff }
          if (typeof payload.browser_url === "string") result.browser_url = payload.browser_url
          result.tab_id = nullableStr(payload.tab_id)
          result.agent_state = nullableStr(payload.agent_state)
          return result
        },
      })
    },

    async listVault(): Promise<VaultSecret[]> {
      return request("GET", "/api/rowser/vault", {
        mutation: false,
        parse: (payload) => {
          const raw = Array.isArray(payload.secrets) ? payload.secrets : []
          return raw.map(normalizeVaultSecret).filter((item): item is VaultSecret => item !== null)
        },
      })
    },

    async logout(): Promise<void> {
      let response: Response
      try {
        response = await fetchImpl(base + "/api/mobile/logout", {
          method: "POST",
          credentials: "same-origin",
          headers: { "X-Requested-With": "panel" },
        })
      } catch {
        throw new ApiError(0, "network", true)
      }
      if (!response.ok && response.status !== 401) {
        throw new ApiError(response.status, response.status >= 500 ? "upstream_unavailable" : "forbidden", response.status >= 500)
      }
    },
  }
}
