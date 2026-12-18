import { shouldAcceptSeq } from "./poll"

export type ThemePref = "system" | "light" | "dark"
export type ParallelismPref = "auto" | "3" | "5" | "10"
export type View = "chat" | "handoff"
export type AuthStatus = "loading" | "authenticated" | "unauthenticated" | "offline" | "error"

export const THEME_KEY = "rowser.theme" as const
export const PARALLELISM_KEY = "rowser.parallelism" as const
export const STORAGE_ALLOWLIST = [THEME_KEY, PARALLELISM_KEY] as const
export type StorageKey = (typeof STORAGE_ALLOWLIST)[number]

export interface StorageLike {
  getItem(key: string): string | null
  setItem(key: string, value: string): void
  removeItem?(key: string): void
}

export function defaultStorage(): StorageLike | null {
  try {
    if (typeof localStorage === "undefined") return null
    return localStorage
  } catch {
    return null
  }
}

export function readStorage(key: StorageKey, storage: StorageLike | null = defaultStorage()): string | null {
  if (!storage) return null
  try {
    return storage.getItem(key)
  } catch {
    return null
  }
}

export function writeStorage(key: StorageKey, value: string, storage: StorageLike | null = defaultStorage()): void {
  if (!storage) return
  try {
    storage.setItem(key, value)
  } catch {
    // storage can be denied; preferences stay in memory for this session
  }
}

export function loadTheme(storage: StorageLike | null = defaultStorage()): ThemePref {
  const raw = readStorage(THEME_KEY, storage)
  return raw === "light" || raw === "dark" || raw === "system" ? raw : "system"
}

export function saveTheme(theme: ThemePref, storage: StorageLike | null = defaultStorage()): void {
  writeStorage(THEME_KEY, theme, storage)
}

export function loadParallelism(storage: StorageLike | null = defaultStorage()): ParallelismPref {
  const raw = readStorage(PARALLELISM_KEY, storage)
  return raw === "auto" || raw === "3" || raw === "5" || raw === "10" ? raw : "auto"
}

export function saveParallelism(value: ParallelismPref, storage: StorageLike | null = defaultStorage()): void {
  writeStorage(PARALLELISM_KEY, value, storage)
}

export function normalizeParallelism(value: string | null | undefined): ParallelismPref {
  return value === "3" || value === "5" || value === "10" ? value : "auto"
}

export interface Profile {
  id: string
  label: string
}

export interface ApiKeyStatus {
  configured: boolean
  updated_at: string | null
  verified: boolean | null
}

export interface Limits {
  max_parallel: number
  parallel_choices: (string | number)[]
  max_goal_chars: number
}

export interface Capabilities {
  hunt: boolean
  stop: boolean
  retry: boolean
  handoff_takeover: boolean
  handoff_inline?: boolean
  vault_read: boolean
  google?: boolean
}

export interface MeResponse {
  ok: true
  profile: Profile
  api_key: ApiKeyStatus
  csrf_token: string
  limits: Limits
  capabilities: Capabilities
  active_chat_id: string | null
  version?: string
}

export interface SourceRef {
  id: string
  url: string
  title: string
  domain: string
}

export interface Agent {
  id: string
  index: number
  state: string
  origin: string | null
  activity: string | null
  result_excerpt: string | null
  error: string | null
  handoff_id: string | null
  started_at?: string | null
  updated_at?: string | null
}

export interface Chat {
  id: string
  parent_chat_id: string | null
  goal: string
  status: string
  seq: number
  parallelism_requested: number
  parallelism_active: number
  queued: number
  created_at: string | null
  updated_at: string | null
  cancel_requested: boolean
  answer: string | null
  sources: SourceRef[]
  summary_state: string
  agents: Agent[]
}

export interface ChatSummary {
  id: string
  goal: string
  status: string
  created_at: string | null
  agent_counts: {
    total: number
    done: number
    failed: number
    needs_human: number
  }
}

export interface Handoff {
  id: string
  chat_id: string
  agent_id: string
  agent_index: number | null
  kind: string
  origin: string | null
  reason: string | null
  activity: string | null
  steps_done: string[]
  steps_done_count: number
  step_failed: string | null
  what_agent_tried: string | null
  state: string
  reported_at: string | null
  acknowledged_at: string | null
  expires_at: string | null
  actions: string[]
}

export interface VaultSecret {
  ref: string
  service: string
  field: string
  origin: string
  updated_at: string
  version: number | null
}

export interface PendingGoal {
  goal: string
  parallelism: ParallelismPref
  parent_chat_id: string | null
}

export interface HandoffActionState {
  id: string
  action: "take" | "return" | "decline"
}

export interface UiState {
  submitting: boolean
  stopping: boolean
  retryingAgentId: string | null
  handoffAction: HandoffActionState | null
  handoffCardError: { id: string; message: string } | null
  handoffNotice: string | null
  browserLink: string | null
  loadingChat: boolean
  offline: boolean
  composerError: string | null
  composerErrorCode: string | null
  composerErrorChatId: string | null
  chatError: string | null
  chatErrorAction: "retry-load" | null
  pendingGoal: PendingGoal | null
  theme: ThemePref
  parallelism: ParallelismPref
  expandedAgents: Record<string, boolean>
  activeHandoffId: string | null
  vault: {
    status: "idle" | "loading" | "ready" | "error"
    secrets: VaultSecret[]
    error: string | null
  }
}

export interface AppState {
  auth: AuthStatus
  bootError: string | null
  profile: Profile | null
  apiKey: ApiKeyStatus
  csrf: string | null
  limits: Limits
  capabilities: Capabilities
  activeChatIdServer: string | null
  view: View
  routeChatId: string | null
  thread: Chat[]
  activeChat: Chat | null
  recents: ChatSummary[]
  handoffs: Handoff[]
  takeovers: Handoff[]
  handoffsLoaded: boolean
  handoffsError: string | null
  ui: UiState
}

export const DEFAULT_API_KEY: ApiKeyStatus = { configured: false, updated_at: null, verified: null }

export const DEFAULT_LIMITS: Limits = {
  max_parallel: 4,
  parallel_choices: ["auto", 3, 5, 10],
  max_goal_chars: 2000,
}

export const DEFAULT_CAPABILITIES: Capabilities = {
  hunt: false,
  stop: false,
  retry: false,
  handoff_takeover: false,
  handoff_inline: false,
  vault_read: false,
  google: false,
}

export function createInitialState(prefs: { theme?: ThemePref; parallelism?: ParallelismPref } = {}): AppState {
  return {
    auth: "loading",
    bootError: null,
    profile: null,
    apiKey: { ...DEFAULT_API_KEY },
    csrf: null,
    limits: { ...DEFAULT_LIMITS, parallel_choices: [...DEFAULT_LIMITS.parallel_choices] },
    capabilities: { ...DEFAULT_CAPABILITIES },
    activeChatIdServer: null,
    view: "chat",
    routeChatId: null,
    thread: [],
    activeChat: null,
    recents: [],
    handoffs: [],
    takeovers: [],
    handoffsLoaded: false,
    handoffsError: null,
    ui: {
      submitting: false,
      stopping: false,
      retryingAgentId: null,
      handoffAction: null,
      handoffCardError: null,
      handoffNotice: null,
      browserLink: null,
      loadingChat: false,
      offline: false,
      composerError: null,
      composerErrorCode: null,
      composerErrorChatId: null,
      chatError: null,
      chatErrorAction: null,
      pendingGoal: null,
      theme: prefs.theme ?? "system",
      parallelism: prefs.parallelism ?? "auto",
      expandedAgents: {},
      activeHandoffId: null,
      vault: { status: "idle", secrets: [], error: null },
    },
  }
}

export interface Store<S> {
  get(): S
  set(next: S): void
  update(fn: (state: S) => S): void
  subscribe(fn: (state: S) => void): () => void
}

export function createStore<S>(initial: S): Store<S> {
  let state = initial
  const subscribers = new Set<(state: S) => void>()
  const emit = () => {
    for (const fn of [...subscribers]) fn(state)
  }
  return {
    get: () => state,
    set: (next) => {
      state = next
      emit()
    },
    update: (fn) => {
      state = fn(state)
      emit()
    },
    subscribe: (fn) => {
      subscribers.add(fn)
      return () => {
        subscribers.delete(fn)
      }
    },
  }
}

export function normalizeApiKey(raw: unknown): ApiKeyStatus {
  if (typeof raw !== "object" || raw === null) return { ...DEFAULT_API_KEY }
  const record = raw as Record<string, unknown>
  return {
    configured: record.configured === true,
    updated_at: typeof record.updated_at === "string" ? record.updated_at : null,
    verified: typeof record.verified === "boolean" ? record.verified : null,
  }
}

export function normalizeLimits(raw: unknown): Limits {
  if (typeof raw !== "object" || raw === null) return { ...DEFAULT_LIMITS, parallel_choices: [...DEFAULT_LIMITS.parallel_choices] }
  const record = raw as Record<string, unknown>
  const maxParallel = typeof record.max_parallel === "number" && Number.isInteger(record.max_parallel) && record.max_parallel > 0 ? record.max_parallel : DEFAULT_LIMITS.max_parallel
  const maxGoal = typeof record.max_goal_chars === "number" && Number.isInteger(record.max_goal_chars) && record.max_goal_chars > 0 ? record.max_goal_chars : DEFAULT_LIMITS.max_goal_chars
  const choices = Array.isArray(record.parallel_choices)
    ? record.parallel_choices.filter((item): item is string | number => typeof item === "string" || typeof item === "number")
    : [...DEFAULT_LIMITS.parallel_choices]
  return {
    max_parallel: maxParallel,
    parallel_choices: choices.length > 0 ? choices : [...DEFAULT_LIMITS.parallel_choices],
    max_goal_chars: maxGoal,
  }
}

export function normalizeCapabilities(raw: unknown): Capabilities {
  const record = typeof raw === "object" && raw !== null ? (raw as Record<string, unknown>) : {}
  return {
    hunt: record.hunt === true,
    stop: record.stop === true,
    retry: record.retry === true,
    handoff_takeover: record.handoff_takeover === true,
    handoff_inline: record.handoff_inline === true,
    vault_read: record.vault_read === true,
    google: record.google === true,
  }
}

export function isTerminalChat(chat: Chat | null | undefined): boolean {
  if (!chat) return false
  return chat.status === "done" || chat.status === "failed" || chat.status === "cancelled" || chat.status === "completed" || chat.status === "stopped"
}

export function isTerminalAgent(agent: Agent): boolean {
  return agent.state === "done" || agent.state === "failed" || agent.state === "cancelled"
}

export function agentsOf(chat: Chat | null | undefined): Agent[] {
  return Array.isArray(chat?.agents) ? chat.agents : []
}

export function countPendingHandoffs(handoffs: Handoff[]): number {
  return handoffs.filter((item) => item.state === "pending").length
}

export function agentCounts(agents: Agent[]): {
  total: number
  queued: number
  running: number
  done: number
  failed: number
  needsHuman: number
  cancelled: number
} {
  const counts = { total: agents.length, queued: 0, running: 0, done: 0, failed: 0, needsHuman: 0, cancelled: 0 }
  for (const agent of agents) {
    if (agent.state === "queued") counts.queued += 1
    else if (agent.state === "running") counts.running += 1
    else if (agent.state === "done") counts.done += 1
    else if (agent.state === "failed") counts.failed += 1
    else if (agent.state === "needs_human") counts.needsHuman += 1
    else if (agent.state === "cancelled") counts.cancelled += 1
  }
  return counts
}

export function applyMe(state: AppState, me: MeResponse): AppState {
  const profile = me.profile && typeof me.profile.label === "string" ? { id: String(me.profile.id ?? "perfil"), label: me.profile.label } : { id: "perfil", label: "Operador" }
  return {
    ...state,
    auth: "authenticated",
    bootError: null,
    profile,
    apiKey: normalizeApiKey(me.api_key),
    csrf: typeof me.csrf_token === "string" ? me.csrf_token : null,
    limits: normalizeLimits(me.limits),
    capabilities: normalizeCapabilities(me.capabilities),
    activeChatIdServer: typeof me.active_chat_id === "string" ? me.active_chat_id : null,
    ui: { ...state.ui, offline: false },
  }
}

export function setUnauthenticated(state: AppState): AppState {
  return {
    ...state,
    auth: "unauthenticated",
    bootError: null,
    profile: null,
    apiKey: { ...DEFAULT_API_KEY },
    csrf: null,
    activeChatIdServer: null,
    view: "chat",
    routeChatId: null,
    thread: [],
    activeChat: null,
    recents: [],
    handoffs: [],
    takeovers: [],
    handoffsLoaded: false,
    handoffsError: null,
    ui: {
      ...state.ui,
      submitting: false,
      stopping: false,
      retryingAgentId: null,
      handoffAction: null,
      handoffCardError: null,
      handoffNotice: null,
      browserLink: null,
      loadingChat: false,
      chatError: null,
      chatErrorAction: null,
      expandedAgents: {},
      activeHandoffId: null,
      vault: { status: "idle", secrets: [], error: null },
    },
  }
}

export function beginSubmit(state: AppState): AppState {
  return {
    ...state,
    ui: {
      ...state.ui,
      submitting: true,
      composerError: null,
      composerErrorCode: null,
      composerErrorChatId: null,
    },
  }
}

export function submitFailed(
  state: AppState,
  message: string,
  code: string | null = null,
  activeChatId: string | null = null,
): AppState {
  return {
    ...state,
    ui: {
      ...state.ui,
      submitting: false,
      composerError: message,
      composerErrorCode: code,
      composerErrorChatId: activeChatId,
    },
  }
}

export function submitSucceeded(state: AppState, chat: Chat): AppState {
  const exists = state.thread.some((item) => item.id === chat.id)
  const thread = exists ? state.thread.map((item) => (item.id === chat.id ? chat : item)) : [...state.thread, chat]
  return {
    ...state,
    view: "chat",
    routeChatId: chat.id,
    thread,
    activeChat: chat,
    ui: {
      ...state.ui,
      submitting: false,
      stopping: false,
      composerError: null,
      composerErrorCode: null,
      composerErrorChatId: null,
      pendingGoal: null,
      chatError: null,
      chatErrorAction: null,
    },
  }
}

export function loadChatSucceeded(state: AppState, chats: Chat[], active: Chat): AppState {
  return {
    ...state,
    view: "chat",
    routeChatId: active.id,
    thread: chats,
    activeChat: active,
    ui: {
      ...state.ui,
      loadingChat: false,
      stopping: false,
      chatError: null,
      chatErrorAction: null,
    },
  }
}

export function acceptChatSnapshot(
  state: AppState,
  snapshot: Chat,
  options: { allowEqual?: boolean } = {},
): AppState {
  const current = state.activeChat
  if (!current || current.id !== snapshot.id) return state
  const fresh = options.allowEqual
    ? Number.isFinite(snapshot.seq) && snapshot.seq >= current.seq
    : shouldAcceptSeq(current.seq, snapshot.seq)
  if (!fresh) return state
  const thread = state.thread.map((item) => (item.id === snapshot.id ? snapshot : item))
  const ui = isTerminalChat(snapshot) ? { ...state.ui, stopping: false } : state.ui
  return { ...state, activeChat: snapshot, thread, ui }
}

export function beginStop(state: AppState): AppState {
  return { ...state, ui: { ...state.ui, stopping: true, chatError: null, chatErrorAction: null } }
}

export function stopFailed(state: AppState, message: string): AppState {
  return { ...state, ui: { ...state.ui, stopping: false, chatError: message, chatErrorAction: null } }
}

export function beginRetry(state: AppState, agentId: string): AppState {
  return { ...state, ui: { ...state.ui, retryingAgentId: agentId, chatError: null, chatErrorAction: null } }
}

export function retryFailed(state: AppState, message: string): AppState {
  return { ...state, ui: { ...state.ui, retryingAgentId: null, chatError: message, chatErrorAction: null } }
}

export function clearThread(state: AppState): AppState {
  return {
    ...state,
    view: "chat",
    routeChatId: null,
    thread: [],
    activeChat: null,
    ui: {
      ...state.ui,
      stopping: false,
      loadingChat: false,
      chatError: null,
      chatErrorAction: null,
      expandedAgents: {},
    },
  }
}

export function answerDisplayText(chat: Chat): string {
  const answer = (chat.answer ?? "").trim()
  if (answer) return answer
  if (chat.summary_state === "failed") {
    const parts = (chat.agents ?? [])
      .filter((agent) => (agent.result_excerpt ?? "").trim() !== "")
      .map((agent) => `${agent.index > 0 ? `Agente ${agent.index}` : "Agente"}: ${(agent.result_excerpt ?? "").trim()}`)
    if (parts.length > 0) return parts.join("\n\n")
  }
  return ""
}

function mergeTakeovers(existing: Handoff[], incoming: Handoff[]): Handoff[] {
  const map = new Map(existing.map((item) => [item.id, item]))
  for (const item of incoming) {
    if (item.state === "taken") map.set(item.id, item)
    else if (item.state === "returned" || item.state === "declined" || item.state === "expired") map.delete(item.id)
  }
  return [...map.values()]
}

export function setHandoffs(state: AppState, handoffs: Handoff[]): AppState {
  const serverIds = new Set(handoffs.map((item) => item.id))
  const vanished = state.handoffs
    .filter((item) => item.state === "pending" && !serverIds.has(item.id))
    .map((item) => ({ ...item, state: "expired" }))
  const preservedRecent = state.handoffs.filter((item) => item.state !== "pending" && !serverIds.has(item.id))
  const merged = [...handoffs, ...preservedRecent, ...vanished]
  const pending = merged.filter((item) => item.state === "pending")
  const current = state.ui.activeHandoffId
  const activeHandoffId = current && pending.some((item) => item.id === current) ? current : pending[0]?.id ?? null
  const takeovers = mergeTakeovers(state.takeovers, handoffs)
  return {
    ...state,
    handoffs: merged,
    takeovers,
    handoffsLoaded: true,
    handoffsError: null,
    ui: { ...state.ui, activeHandoffId },
  }
}

export function beginHandoffAction(state: AppState, id: string, action: "take" | "return" | "decline"): AppState {
  return {
    ...state,
    ui: {
      ...state.ui,
      handoffAction: { id, action },
      handoffCardError: null,
      handoffNotice: null,
      browserLink: null,
    },
  }
}

export function applyHandoffResult(
  state: AppState,
  handoff: Handoff,
  notice: string | null,
  browserLink: string | null = null,
): AppState {
  const exists = state.handoffs.some((item) => item.id === handoff.id)
  const handoffs = exists
    ? state.handoffs.map((item) => (item.id === handoff.id ? handoff : item))
    : [...state.handoffs, handoff]
  const pending = handoffs.filter((item) => item.state === "pending")
  const current = state.ui.activeHandoffId
  const activeHandoffId = current && current !== handoff.id && pending.some((item) => item.id === current)
    ? current
    : pending[0]?.id ?? null
  let takeovers = [...state.takeovers]
  if (handoff.state === "taken") {
    const index = takeovers.findIndex((item) => item.id === handoff.id)
    if (index >= 0) takeovers[index] = handoff
    else takeovers.push(handoff)
  } else if (handoff.state === "returned" || handoff.state === "declined" || handoff.state === "expired" || handoff.state === "pending") {
    takeovers = takeovers.filter((item) => item.id !== handoff.id)
  }
  return {
    ...state,
    handoffs,
    takeovers,
    ui: {
      ...state.ui,
      handoffAction: null,
      handoffCardError: null,
      handoffNotice: notice,
      browserLink,
      activeHandoffId,
    },
  }
}

export function handoffActionFailed(state: AppState, id: string, message: string): AppState {
  return {
    ...state,
    ui: {
      ...state.ui,
      handoffAction: null,
      handoffCardError: { id, message },
    },
  }
}

export function selectHandoff(state: AppState, id: string): AppState {
  return {
    ...state,
    ui: {
      ...state.ui,
      activeHandoffId: id,
      handoffCardError: null,
      handoffNotice: null,
      browserLink: null,
    },
  }
}
