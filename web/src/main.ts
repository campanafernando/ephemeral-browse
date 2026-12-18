import "../styles/tokens.css"
import "../styles/app.css"
import { ApiError, createApi } from "./api"
import { byId } from "./dom"
import { messageForCode, msg } from "./i18n"
import { Poller, shouldAcceptSeq } from "./poll"
import { autoGrow, initComposer, prefillGoal, renderChatList, syncComposer } from "./render/composer"
import { initDialogs } from "./render/dialogs"
import { announce, renderBanner, renderChatError, renderComposerFeedback } from "./render/feedback"
import { renderHandoffScreen, renderTakeoverBanner } from "./render/handoff"
import { createThreadView } from "./render/thread"
import {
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
  createStore,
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
  type AppState,
  type Chat,
  type MeResponse,
  type ParallelismPref,
  type ThemePref,
} from "./state"

type Route = { kind: "main" } | { kind: "chat"; chatId: string | null } | { kind: "handoff" }

function parseRoute(hash: string): Route {
  const raw = hash.startsWith("#") ? hash.slice(1) : hash
  if (raw === "main") return { kind: "main" }
  if (raw === "/handoff") return { kind: "handoff" }
  if (raw.startsWith("/chat/")) {
    const encoded = raw.slice("/chat/".length)
    if (!encoded) return { kind: "chat", chatId: null }
    try {
      return { kind: "chat", chatId: decodeURIComponent(encoded) }
    } catch {
      return { kind: "chat", chatId: null }
    }
  }
  return { kind: "chat", chatId: null }
}

function applyTheme(theme: ThemePref): void {
  if (theme === "light" || theme === "dark") document.documentElement.dataset.theme = theme
  else delete document.documentElement.dataset.theme
}

const store = createStore(createInitialState({ theme: loadTheme(), parallelism: loadParallelism() }))
const api = createApi({})
applyTheme(store.get().ui.theme)

let chatPoller: Poller | null = null
let chatPollerChatId: string | null = null
let handoffPoller: Poller | null = null
let authRetryTimer: ReturnType<typeof setTimeout> | null = null
let authRetryAttempt = 0

function errorMessage(error: unknown): string {
  if (error instanceof ApiError) return messageForCode(error.code, error.status)
  return msg("error.generic")
}

function safeBrowserPath(value: string | null | undefined): string | null {
  if (typeof value !== "string" || !value.startsWith("/") || value.startsWith("//")) return null
  if (value.includes("\\") || /[\u0000-\u001f\u007f\s]/.test(value)) return null
  return value
}

function setComposerError(message: string, code: string | null = null, activeChatId: string | null = null): void {
  store.update((state) => ({
    ...state,
    ui: {
      ...state.ui,
      composerError: message,
      composerErrorCode: code,
      composerErrorChatId: activeChatId,
    },
  }))
}

function handleUnauthenticated(): void {
  clearAuthRetry()
  stopChatPolling()
  handoffPoller?.stop()
  store.update(setUnauthenticated)
}

function clearAuthRetry(): void {
  if (authRetryTimer !== null) {
    clearTimeout(authRetryTimer)
    authRetryTimer = null
  }
}

function stopChatPolling(): void {
  chatPoller?.stop()
  chatPoller = null
  chatPollerChatId = null
}

function announceTransitions(prev: Chat | null, next: Chat): void {
  const previous = new Map<string, string>()
  if (prev) for (const agent of prev.agents) previous.set(agent.id, agent.state)
  for (const agent of next.agents) {
    if (agent.state === "needs_human" && previous.get(agent.id) !== "needs_human") {
      announce(msg("announce.agentNeedsHuman", { n: agent.index }))
    }
  }
  if (isTerminalChat(next) && (!prev || !isTerminalChat(prev))) {
    if (next.status === "cancelled" || next.status === "stopped") announce(msg("announce.searchStopped"))
    else announce(msg("announce.searchDone"))
  }
}

function startChatPolling(chatId: string): void {
  if (chatPoller && chatPollerChatId === chatId && chatPoller.active) {
    chatPoller.triggerNow()
    return
  }
  stopChatPolling()
  chatPollerChatId = chatId
  const poller = new Poller({
    intervalMs: 2000,
    isVisible: () => document.visibilityState === "visible",
    isOnline: () => navigator.onLine !== false && !store.get().ui.offline,
    async run(signal) {
      const state = store.get()
      const active = state.activeChat
      if (!active || active.id !== chatId || isTerminalChat(active)) return false
      let snapshot: Chat
      try {
        snapshot = await api.getChat(chatId, signal)
      } catch (error) {
        if (error instanceof ApiError) {
          if (error.code === "aborted") return true
          if (error.status === 401) {
            handleUnauthenticated()
            return false
          }
          if (error.code === "chat_not_found") {
            store.update((s) => ({
              ...s,
              ui: { ...s.ui, chatError: msg("error.chat_not_found"), chatErrorAction: null },
            }))
            if (chatPollerChatId === chatId) {
              chatPoller = null
              chatPollerChatId = null
            }
            return false
          }
        }
        throw error
      }
      const latest = store.get()
      if (!latest.activeChat || latest.activeChat.id !== chatId) return false
      const before = latest.activeChat
      if (shouldAcceptSeq(before.seq, snapshot.seq)) {
        store.update((s) => acceptChatSnapshot(s, snapshot))
        announceTransitions(before, snapshot)
      }
      if (snapshot.agents.some((agent) => agent.state === "needs_human")) handoffPoller?.triggerNow()
      if (isTerminalChat(snapshot)) {
        if (chatPollerChatId === chatId) {
          chatPoller = null
          chatPollerChatId = null
        }
        void refreshRecents()
        handoffPoller?.triggerNow()
        return false
      }
      return true
    },
  })
  chatPoller = poller
  poller.start(true)
}

async function refreshChatOnce(chatId: string): Promise<void> {
  try {
    const snapshot = await api.getChat(chatId)
    const state = store.get()
    if (!state.activeChat || state.activeChat.id !== chatId) return
    if (shouldAcceptSeq(state.activeChat.seq, snapshot.seq)) {
      store.update((s) => acceptChatSnapshot(s, snapshot))
      announceTransitions(state.activeChat, snapshot)
    }
  } catch (error) {
    if (error instanceof ApiError && error.status === 401) handleUnauthenticated()
  }
}

async function refreshRecents(): Promise<void> {
  if (store.get().auth !== "authenticated") return
  try {
    const chats = await api.listChats(20)
    if (store.get().auth === "authenticated") store.update((s) => ({ ...s, recents: chats }))
  } catch (error) {
    if (error instanceof ApiError && error.status === 401) handleUnauthenticated()
  }
}

function ensureHandoffPoller(): void {
  if (!handoffPoller) {
    handoffPoller = new Poller({
      intervalMs: () =>
        store.get().view === "handoff" || countPendingHandoffs(store.get().handoffs) > 0 ? 2000 : 5000,
      isVisible: () => document.visibilityState === "visible",
      isOnline: () => navigator.onLine !== false && !store.get().ui.offline,
      async run(signal) {
        try {
          const handoffs = await api.listHandoffs(signal)
          store.update((s) => setHandoffs(s, handoffs))
          return true
        } catch (error) {
          if (error instanceof ApiError) {
            if (error.code === "aborted") return true
            if (error.status === 401) {
              handleUnauthenticated()
              return false
            }
          }
          store.update((s) => ({ ...s, handoffsError: errorMessage(error) }))
          throw error
        }
      },
    })
  }
  if (!handoffPoller.active) handoffPoller.start(true)
}

async function loadChat(id: string): Promise<void> {
  stopChatPolling()
  store.update((s) => ({
    ...s,
    view: "chat",
    routeChatId: id,
    ui: { ...s.ui, loadingChat: true, chatError: null, chatErrorAction: null },
  }))
  try {
    const chat = await api.getChat(id)
    const chain: Chat[] = [chat]
    const seen = new Set<string>([chat.id])
    let parentId = chat.parent_chat_id
    while (parentId && !seen.has(parentId) && chain.length < 5) {
      seen.add(parentId)
      try {
        const parent = await api.getChat(parentId)
        chain.unshift(parent)
        parentId = parent.parent_chat_id
      } catch {
        break
      }
    }
    store.update((s) => loadChatSucceeded(s, chain, chat))
    if (!isTerminalChat(chat)) startChatPolling(chat.id)
  } catch (error) {
    if (error instanceof ApiError && error.status === 401) {
      handleUnauthenticated()
      return
    }
    const message =
      error instanceof ApiError && error.code === "chat_not_found" ? msg("error.chat_not_found") : msg("chat.loadError")
    store.update((s) => ({
      ...s,
      ui: {
        ...s.ui,
        loadingChat: false,
        chatError: message,
        chatErrorAction: error instanceof ApiError && error.code === "chat_not_found" ? null : "retry-load",
      },
    }))
  }
}

function resetNewResearch(focusGoal: boolean): void {
  stopChatPolling()
  store.update(clearThread)
  if (location.hash !== "#/") history.replaceState(null, "", "#/")
  if (focusGoal) byId<HTMLTextAreaElement>("goal").focus()
}

function submitFromComposer(): void {
  const goalEl = byId<HTMLTextAreaElement>("goal")
  const parEl = byId<HTMLSelectElement>("parallelism")
  const state = store.get()
  const active = state.activeChat
  const parent = active && isTerminalChat(active) && state.thread.some((chat) => chat.id === active.id) ? active.id : null
  void submitGoal(goalEl.value, normalizeParallelism(parEl.value), parent)
}

async function submitGoal(goalRaw: string, parallelism: ParallelismPref, parentChatId: string | null): Promise<void> {
  const goal = goalRaw.trim()
  const state = store.get()
  if (!goal) {
    setComposerError(msg("error.emptyGoal"))
    byId<HTMLTextAreaElement>("goal").focus()
    return
  }
  if (goal.length > state.limits.max_goal_chars) {
    setComposerError(msg("error.longGoal", { n: state.limits.max_goal_chars }))
    return
  }
  if (state.ui.submitting) return
  if (state.auth === "unauthenticated") {
    setComposerError(msg("error.unauthSubmit"))
    return
  }
  if (state.auth !== "authenticated") {
    setComposerError(msg(state.ui.offline || navigator.onLine === false ? "error.offline" : "error.notReady"))
    return
  }
  if (navigator.onLine === false || state.ui.offline) {
    setComposerError(msg("error.offline"))
    return
  }
  if (!state.apiKey.configured) {
    store.update((s) => ({
      ...s,
      ui: { ...s.ui, pendingGoal: { goal, parallelism, parent_chat_id: parentChatId } },
    }))
    dialogs.openKey("connect", byId<HTMLTextAreaElement>("goal"))
    return
  }
  store.update(beginSubmit)
  try {
    const chat = await api.createChat({ goal, parallelism, parent_chat_id: parentChatId })
    store.update((s) => submitSucceeded(s, chat))
    const goalEl = byId<HTMLTextAreaElement>("goal")
    goalEl.value = ""
    autoGrow(goalEl)
    const targetHash = `#/chat/${encodeURIComponent(chat.id)}`
    if (location.hash !== targetHash) location.hash = targetHash
    if (isTerminalChat(chat)) {
      announce(msg("announce.searchDone"))
    } else {
      announce(msg("announce.searchStarted"))
      const hasWaiting = chat.agents.some((agent) => agent.state === "needs_human")
      if (hasWaiting) announceTransitions(null, chat)
      startChatPolling(chat.id)
    }
    handoffPoller?.triggerNow()
    void refreshRecents()
  } catch (error) {
    if (error instanceof ApiError && error.status === 401) {
      handleUnauthenticated()
      setComposerError(msg("error.unauthorized"), "unauthorized", null)
      return
    }
    const activeChatId = error instanceof ApiError ? error.activeChatId ?? null : null
    store.update((s) =>
      submitFailed(s, errorMessage(error), error instanceof ApiError ? error.code : null, activeChatId),
    )
  }
}

async function stopChat(chatId: string): Promise<void> {
  const state = store.get()
  const chat = state.activeChat
  if (!chat || chat.id !== chatId || state.ui.stopping || isTerminalChat(chat)) return
  const before = chat
  store.update(beginStop)
  try {
    const updated = await api.stopChat(chatId)
    store.update((s) => {
      const merged = acceptChatSnapshot(s, updated, { allowEqual: true })
      return { ...merged, ui: { ...merged.ui, stopping: false } }
    })
    announceTransitions(before, updated)
    if (isTerminalChat(updated)) {
      stopChatPolling()
      void refreshRecents()
    } else {
      startChatPolling(chatId)
    }
    handoffPoller?.triggerNow()
  } catch (error) {
    if (error instanceof ApiError && error.status === 401) {
      handleUnauthenticated()
      return
    }
    store.update((s) => stopFailed(s, errorMessage(error)))
  }
}

async function retryAgent(chatId: string, agentId: string): Promise<void> {
  const state = store.get()
  const chat = state.activeChat
  if (!chat || chat.id !== chatId || state.ui.retryingAgentId) return
  const before = chat
  store.update((s) => beginRetry(s, agentId))
  try {
    const updated = await api.retryAgent(chatId, agentId)
    store.update((s) => {
      const merged = acceptChatSnapshot(s, updated, { allowEqual: true })
      return { ...merged, ui: { ...merged.ui, retryingAgentId: null } }
    })
    announceTransitions(before, updated)
    if (!isTerminalChat(updated)) startChatPolling(chatId)
    void refreshRecents()
  } catch (error) {
    if (error instanceof ApiError && error.status === 401) {
      handleUnauthenticated()
      return
    }
    store.update((s) => retryFailed(s, errorMessage(error)))
  }
}

async function copyAnswer(chatId: string): Promise<void> {
  const chat = store.get().thread.find((item) => item.id === chatId)
  const answer = chat ? answerDisplayText(chat) : ""
  if (!answer) return
  try {
    if (navigator.clipboard && typeof navigator.clipboard.writeText === "function") {
      await navigator.clipboard.writeText(answer)
      announce(msg("announce.copied"))
    } else {
      announce(msg("announce.copyFailed"))
    }
  } catch {
    announce(msg("announce.copyFailed"))
  }
}

function exportAnswer(chatId: string): void {
  const chat = store.get().thread.find((item) => item.id === chatId)
  if (!chat) return
  const sources = chat.sources ?? []
  const lines: string[] = [chat.goal, ""]
  const text = answerDisplayText(chat)
  if (text) lines.push(text, "")
  if (sources.length > 0) {
    lines.push(msg("chat.exportSources"), "")
    sources.forEach((source, index) => lines.push(`${index + 1}. ${source.url}`))
    lines.push("")
  }
  const blob = new Blob([lines.join("\n")], { type: "text/markdown;charset=utf-8" })
  const url = URL.createObjectURL(blob)
  const link = document.createElement("a")
  link.href = url
  link.download = `rowser-pesquisa-${chat.id.replace(/[^a-zA-Z0-9_-]/g, "") || "resultado"}.md`
  link.rel = "noopener"
  document.body.append(link)
  link.click()
  link.remove()
  setTimeout(() => URL.revokeObjectURL(url), 1000)
  announce(msg("announce.exported"))
}

async function runHandoffAction(handoffId: string, action: "take" | "return" | "decline"): Promise<void> {
  const state = store.get()
  if (state.ui.handoffAction) return
  if (state.capabilities.handoff_takeover !== true) return
  const item = state.handoffs.find((handoff) => handoff.id === handoffId) ?? state.takeovers.find((handoff) => handoff.id === handoffId)
  if (!item) return
  const allowed = action === "take" ? item.state === "pending" : item.state === "pending" || item.state === "taken"
  if (!allowed) return
  store.update((s) => beginHandoffAction(s, handoffId, action))
  try {
    const result = await api.handoffAction(handoffId, action)
    const notice =
      action === "take"
        ? msg("handoff.takeNotice")
        : action === "return"
          ? msg("handoff.returnNotice")
          : msg("handoff.declineNotice")
    const browserPath = action === "take" ? safeBrowserPath(result.browser_url) ?? "/" : null
    store.update((s) => applyHandoffResult(s, result.handoff, notice, browserPath))
    if (action === "take") {
      const target = browserPath ?? "/"
      try {
        window.open(target, "_blank", "noopener,noreferrer")
      } catch {
        // popup blocked; the notice carries a manual link
      }
      announce(msg("announce.handoffTaken"))
    } else if (action === "return") {
      announce(msg("announce.handoffReturned"))
    } else {
      announce(msg("announce.handoffDeclined"))
    }
    handoffPoller?.triggerNow()
    const active = store.get().activeChat
    if (active && active.id === item.chat_id) {
      if (!isTerminalChat(active)) startChatPolling(active.id)
      else if (action === "return") void refreshChatOnce(active.id)
    }
  } catch (error) {
    if (error instanceof ApiError && error.status === 401) {
      handleUnauthenticated()
      return
    }
    store.update((s) => handoffActionFailed(s, handoffId, errorMessage(error)))
    if (error instanceof ApiError && (error.status === 404 || error.status === 409)) handoffPoller?.triggerNow()
  }
}

function renderHeader(state: AppState): void {
  const link = byId<HTMLAnchorElement>("handoff-link")
  const badge = byId<HTMLElement>("handoff-badge")
  const pending = countPendingHandoffs(state.handoffs)
  if (badge.textContent !== (pending > 0 ? String(pending) : "")) badge.textContent = pending > 0 ? String(pending) : ""
  badge.hidden = pending === 0
  if (pending === 0) link.setAttribute("aria-label", msg("header.handoff"))
  else if (pending === 1) link.setAttribute("aria-label", msg("header.handoffPendingOne"))
  else link.setAttribute("aria-label", msg("header.handoffPendingMany", { n: pending }))
  if (state.view === "handoff") link.setAttribute("aria-current", "page")
  else link.removeAttribute("aria-current")

  const dot = byId<HTMLElement>("profile-dot")
  const label = byId<HTMLElement>("profile-label")
  dot.classList.remove("dot-ok", "dot-attention")
  let text = msg("header.profileLoading")
  if (state.auth === "unauthenticated") {
    text = msg("header.profileLogin")
  } else if (state.auth === "authenticated") {
    if (state.apiKey.configured) {
      text = msg("header.profileActive")
      dot.classList.add("dot-ok")
    } else {
      text = msg("header.profileNeedsKey")
      dot.classList.add("dot-attention")
    }
  }
  if (label.textContent !== text) label.textContent = text

  const running = byId<HTMLAnchorElement>("running-indicator")
  const active = state.activeChat
  const showRunning = state.view === "handoff" && active !== null && !isTerminalChat(active)
  running.hidden = !showRunning
  if (showRunning && active) {
    const href = `#/chat/${encodeURIComponent(active.id)}`
    if (running.getAttribute("href") !== href) running.setAttribute("href", href)
    running.setAttribute("aria-label", msg("header.runningIndicatorAria"))
  }
}

function renderRoute(state: AppState): void {
  const chatView = byId<HTMLElement>("chat-view")
  const handoffView = byId<HTMLElement>("handoff-view")
  chatView.hidden = state.view !== "chat"
  handoffView.hidden = state.view !== "handoff"
  const busy = state.auth === "loading" ? "true" : "false"
  if (chatView.getAttribute("aria-busy") !== busy) chatView.setAttribute("aria-busy", busy)
}

const threadView = createThreadView()

const dialogs = initDialogs({
  saveKey: async (apiKey) => {
    const result = await api.saveKey(apiKey)
    let me: MeResponse | null = null
    try {
      me = await api.getMe()
    } catch (error) {
      if (error instanceof ApiError && error.status === 401) {
        handleUnauthenticated()
        throw error
      }
    }
    store.update((state) => {
      const base = me ? applyMe(state, me) : { ...state, apiKey: result.api_key }
      return {
        ...base,
        ui: { ...base.ui, offline: false, composerError: null, composerErrorCode: null, composerErrorChatId: null },
      }
    })
    announce(msg("announce.keySaved"))
    const pending = store.get().ui.pendingGoal
    if (pending) {
      store.update((state) => ({ ...state, ui: { ...state.ui, pendingGoal: null } }))
      setTimeout(() => {
        void submitGoal(pending.goal, pending.parallelism, pending.parent_chat_id)
      }, 0)
    }
  },
  deleteKey: async () => {
    const result = await api.deleteKey()
    store.update((state) => ({ ...state, apiKey: result.api_key }))
    announce(msg("announce.keyRemoved"))
  },
  logout: async () => {
    await api.logout()
    location.assign("/login")
  },
  loadVault: async () => {
    if (store.get().auth !== "authenticated") return
    store.update((state) => ({
      ...state,
      ui: { ...state.ui, vault: { status: "loading", secrets: [], error: null } },
    }))
    try {
      const secrets = await api.listVault()
      store.update((state) => ({
        ...state,
        ui: { ...state.ui, vault: { status: "ready", secrets, error: null } },
      }))
    } catch (error) {
      if (error instanceof ApiError && error.status === 401) handleUnauthenticated()
      store.update((state) => ({
        ...state,
        ui: { ...state.ui, vault: { status: "error", secrets: [], error: errorMessage(error) } },
      }))
    }
  },
  onThemeChange: (theme) => {
    saveTheme(theme)
    applyTheme(theme)
    store.update((state) => ({ ...state, ui: { ...state.ui, theme } }))
  },
  onKeyDialogClosed: () => {
    if (store.get().ui.pendingGoal) {
      store.update((state) => ({ ...state, ui: { ...state.ui, pendingGoal: null } }))
    }
  },
})

function render(): void {
  const state = store.get()
  renderHeader(state)
  renderTakeoverBanner(state)
  renderBanner(state)
  renderRoute(state)
  syncComposer(state)
  renderChatList(state)
  renderComposerFeedback(state)
  renderChatError(state)
  threadView.render(state)
  renderHandoffScreen(state)
  dialogs.sync(state)
}

function onComposerInput(): void {
  if (store.get().ui.composerError) {
    store.update((state) => ({
      ...state,
      ui: { ...state.ui, composerError: null, composerErrorCode: null, composerErrorChatId: null },
    }))
  }
}

function handleRouteChange(): void {
  const route = parseRoute(location.hash)
  if (route.kind === "main") {
    byId("main").focus({ preventScroll: true })
    return
  }
  const state = store.get()
  if (route.kind === "handoff") {
    store.update((s) => ({ ...s, view: "handoff", routeChatId: null }))
    byId<HTMLHeadingElement>("handoff-title").focus({ preventScroll: true })
    if (state.auth === "authenticated") {
      ensureHandoffPoller()
      handoffPoller?.triggerNow()
    }
    return
  }
  if (route.chatId) {
    if (state.auth === "authenticated") {
      if (state.activeChat?.id === route.chatId) {
        store.update((s) => ({ ...s, view: "chat", routeChatId: route.chatId }))
      } else {
        void loadChat(route.chatId)
      }
    } else {
      store.update((s) => ({ ...s, view: "chat", routeChatId: route.chatId }))
    }
    byId<HTMLHeadingElement>("chat-title").focus({ preventScroll: true })
    return
  }
  stopChatPolling()
  store.update(clearThread)
  byId<HTMLHeadingElement>("chat-title").focus({ preventScroll: true })
}

function retryConnection(): void {
  const state = store.get()
  if (state.auth === "authenticated") {
    if (navigator.onLine === false) {
      store.update((s) => ({ ...s, ui: { ...s.ui, offline: true } }))
      return
    }
    store.update((s) => ({ ...s, ui: { ...s.ui, offline: false } }))
    chatPoller?.refresh()
    chatPoller?.triggerNow()
    if (store.get().view === "handoff") ensureHandoffPoller()
    handoffPoller?.triggerNow()
    return
  }
  if (navigator.onLine === false) {
    store.update((s) => ({ ...s, auth: "offline", ui: { ...s.ui, offline: true } }))
    return
  }
  void boot()
}

function scheduleAuthRetry(): void {
  if (authRetryTimer !== null) return
  authRetryAttempt += 1
  const delays = [2000, 4000, 8000, 15000]
  const delay = delays[Math.min(authRetryAttempt - 1, delays.length - 1)] ?? 15000
  authRetryTimer = setTimeout(() => {
    authRetryTimer = null
    if (navigator.onLine === false) {
      scheduleAuthRetry()
      return
    }
    void boot()
  }, delay)
}

async function afterAuth(me: MeResponse): Promise<void> {
  const route = parseRoute(location.hash)
  if (route.kind === "handoff") {
    store.update((s) => ({ ...s, view: "handoff", routeChatId: null }))
    ensureHandoffPoller()
    void refreshRecents()
    return
  }
  if (route.kind === "chat" && route.chatId) {
    store.update((s) => ({ ...s, view: "chat", routeChatId: route.chatId }))
    ensureHandoffPoller()
    void refreshRecents()
    await loadChat(route.chatId)
    return
  }
  if (me.active_chat_id) {
    store.update((s) => ({ ...s, view: "chat", routeChatId: me.active_chat_id }))
    ensureHandoffPoller()
    void refreshRecents()
    await loadChat(me.active_chat_id)
    if (store.get().activeChat?.id === me.active_chat_id) {
      const target = `#/chat/${encodeURIComponent(me.active_chat_id)}`
      if (location.hash !== target) history.replaceState(null, "", target)
    }
    return
  }
  store.update((s) => ({ ...s, view: "chat", routeChatId: null }))
  ensureHandoffPoller()
  void refreshRecents()
}

async function boot(): Promise<void> {
  clearAuthRetry()
  store.update((state) => ({ ...state, auth: "loading", bootError: null }))
  try {
    const me = await api.getMe()
    authRetryAttempt = 0
    store.update((state) => applyMe(state, me))
    await afterAuth(me)
  } catch (error) {
    if (error instanceof ApiError && error.status === 401) {
      store.update(setUnauthenticated)
      return
    }
    if (error instanceof ApiError && (error.code === "network" || error.status === 0)) {
      store.update((state) => ({ ...state, auth: "offline", bootError: "offline" }))
    } else {
      store.update((state) => ({
        ...state,
        auth: "error",
        bootError: error instanceof ApiError ? errorMessage(error) : msg("banner.error"),
      }))
    }
    scheduleAuthRetry()
  }
}

initComposer({
  onSubmit: submitFromComposer,
  onParallelismChange: (value) => {
    saveParallelism(value)
    store.update((state) => ({ ...state, ui: { ...state.ui, parallelism: value } }))
  },
  onInput: onComposerInput,
})

byId<HTMLButtonElement>("profile-button").addEventListener("click", () => {
  dialogs.openProfile(byId<HTMLButtonElement>("profile-button"))
})

byId<HTMLElement>("banner").addEventListener("click", (event) => {
  if (!(event.target instanceof Element)) return
  const target = event.target.closest<HTMLElement>("[data-action]")
  if (target?.dataset.action === "retry-connection") retryConnection()
})

byId<HTMLElement>("main").addEventListener("click", (event) => {
  if (!(event.target instanceof Element)) return
  const target = event.target.closest<HTMLElement>("[data-action]")
  if (!target) return
  const action = target.dataset.action
  if (action === "retry-load-chat") {
    const id = store.get().routeChatId
    if (id) void loadChat(id)
  } else if (action === "retry-handoffs") {
    if (!handoffPoller?.active) ensureHandoffPoller()
    else handoffPoller.triggerNow()
  }
})

byId<HTMLElement>("thread").addEventListener("click", (event) => {
  if (!(event.target instanceof Element)) return
  const target = event.target.closest<HTMLElement>("[data-action]")
  if (!target) return
  const action = target.dataset.action
  const chatId = target.dataset.chatId ?? ""
  if (action === "toggle-agent") {
    const key = `${chatId}:${target.dataset.agentId ?? ""}`
    store.update((state) => ({
      ...state,
      ui: { ...state.ui, expandedAgents: { ...state.ui.expandedAgents, [key]: !state.ui.expandedAgents[key] } },
    }))
  } else if (action === "stop-chat") {
    void stopChat(chatId)
  } else if (action === "retry-agent") {
    void retryAgent(chatId, target.dataset.agentId ?? "")
  } else if (action === "copy-answer") {
    void copyAnswer(chatId)
  } else if (action === "export-answer") {
    exportAnswer(chatId)
  } else if (action === "new-research") {
    resetNewResearch(true)
  } else if (action === "prefill") {
    prefillGoal(target.dataset.prefill ?? "")
  }
})

byId<HTMLElement>("takeover-banner").addEventListener("click", (event) => {
  if (!(event.target instanceof Element)) return
  const target = event.target.closest<HTMLElement>("[data-action]")
  if (!target) return
  if (target.dataset.action === "handoff-return") {
    if (!(target as HTMLButtonElement).disabled) void runHandoffAction(target.dataset.handoffId ?? "", "return")
  }
})

byId<HTMLElement>("handoff-list").addEventListener("click", (event) => {
  if (!(event.target instanceof Element)) return
  const target = event.target.closest<HTMLElement>("[data-action]")
  if (!target) return
  const action = target.dataset.action
  const handoffId = target.dataset.handoffId ?? ""
  if (action === "select-handoff") {
    store.update((state) => selectHandoff(state, handoffId))
  } else if (action === "handoff-take") {
    if (!(target as HTMLButtonElement).disabled) void runHandoffAction(handoffId, "take")
  } else if (action === "handoff-return") {
    if (!(target as HTMLButtonElement).disabled) void runHandoffAction(handoffId, "return")
  } else if (action === "handoff-decline") {
    if (!(target as HTMLButtonElement).disabled) void runHandoffAction(handoffId, "decline")
  }
})

const brandLink = document.querySelector<HTMLAnchorElement>("a.brand")
brandLink?.addEventListener("click", (event) => {
  if (location.hash === "#/" || location.hash === "" || location.hash === "#") {
    event.preventDefault()
    resetNewResearch(true)
  }
})

document.querySelector<HTMLAnchorElement>(".skip-link")?.addEventListener("click", (event) => {
  event.preventDefault()
  byId("main").focus({ preventScroll: true })
})

window.addEventListener("hashchange", handleRouteChange)

window.addEventListener("online", () => {
  store.update((state) => ({ ...state, ui: { ...state.ui, offline: false } }))
  const state = store.get()
  if (state.auth === "offline" || state.auth === "error") {
    void boot()
    return
  }
  if (state.auth === "authenticated") {
    chatPoller?.refresh()
    handoffPoller?.refresh()
  }
})

window.addEventListener("offline", () => {
  store.update((state) => ({ ...state, ui: { ...state.ui, offline: true } }))
  chatPoller?.refresh()
  handoffPoller?.refresh()
})

document.addEventListener("visibilitychange", () => {
  chatPoller?.refresh()
  handoffPoller?.refresh()
})

store.subscribe(render)
render()
void boot()
