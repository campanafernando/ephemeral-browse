import { byId, clear, el, setText } from "../dom"
import { relativeTime } from "../format"
import { msg } from "../i18n"
import { isTerminalChat, normalizeParallelism, type AppState, type ChatSummary, type ParallelismPref } from "../state"

export interface ComposerHandlers {
  onSubmit(): void
  onParallelismChange(value: ParallelismPref): void
  onInput(): void
}

export function autoGrow(textarea: HTMLTextAreaElement): void {
  const supports =
    typeof CSS !== "undefined" && typeof CSS.supports === "function" && CSS.supports("field-sizing", "content")
  if (supports) return
  const lines = textarea.value.split("\n").length
  textarea.rows = Math.max(1, Math.min(6, lines))
}

export function prefillGoal(text: string): void {
  const goal = byId<HTMLTextAreaElement>("goal")
  goal.value = text
  autoGrow(goal)
  goal.focus()
}

function recentsStatus(status: string): string {
  if (status === "running" || status === "queued" || status === "pending") return msg("recents.statusRunning")
  if (status === "done" || status === "completed") return msg("recents.statusDone")
  if (status === "failed") return msg("recents.statusFailed")
  if (status === "cancelled" || status === "stopped") return msg("recents.statusCancelled")
  return "—"
}

export function initComposer(handlers: ComposerHandlers): void {
  const form = byId<HTMLFormElement>("composer")
  const goal = byId<HTMLTextAreaElement>("goal")
  const parallelism = byId<HTMLSelectElement>("parallelism")
  const suggestions = byId<HTMLElement>("suggestions")

  form.addEventListener("submit", (event) => {
    event.preventDefault()
    handlers.onSubmit()
  })
  goal.addEventListener("keydown", (event) => {
    if (event.key === "Enter" && (event.ctrlKey || event.metaKey)) {
      event.preventDefault()
      handlers.onSubmit()
    }
  })
  goal.addEventListener("input", () => {
    autoGrow(goal)
    handlers.onInput()
  })
  parallelism.addEventListener("change", () => {
    handlers.onParallelismChange(normalizeParallelism(parallelism.value))
  })

  const suggestionsList = [msg("empty.suggestion1"), msg("empty.suggestion2"), msg("empty.suggestion3")]
  for (const text of suggestionsList) {
    suggestions.append(
      el("button", { class: "btn btn-secondary btn-pill", type: "button", "data-prefill": text }, [text]),
    )
  }
  suggestions.addEventListener("click", (event) => {
    const target = event.target instanceof Element ? event.target.closest<HTMLElement>("[data-prefill]") : null
    if (!target) return
    prefillGoal(target.dataset.prefill ?? "")
  })
}

export function syncComposer(state: AppState): void {
  const goal = byId<HTMLTextAreaElement>("goal")
  const parallelism = byId<HTMLSelectElement>("parallelism")
  const send = byId<HTMLButtonElement>("send")
  const hint = byId<HTMLElement>("parallelism-hint")

  const maxChars = state.limits.max_goal_chars
  if (goal.maxLength !== maxChars) goal.maxLength = maxChars

  const pref = state.ui.parallelism
  if (parallelism.value !== pref) parallelism.value = pref

  send.disabled = state.ui.submitting || state.auth === "loading"
  setText(send, state.ui.submitting ? msg("action.sending") : msg("action.search"))

  const followup = state.thread.length > 0 && state.activeChat !== null && isTerminalChat(state.activeChat)
  const placeholder = followup ? msg("chat.placeholderFollowup") : msg("chat.placeholderEmpty")
  if (goal.placeholder !== placeholder) goal.placeholder = placeholder

  const requested = pref === "auto" ? null : Number(pref)
  if (requested !== null && Number.isFinite(requested) && requested > state.limits.max_parallel) {
    setText(hint, msg("chat.capHint", { max: state.limits.max_parallel }))
    hint.hidden = false
  } else if (!hint.hidden) {
    hint.hidden = true
  }
}

let recentsSig = ""

function renderRecents(state: AppState): void {
  const section = byId<HTMLElement>("recents")
  const list = byId<HTMLUListElement>("recents-list")
  const chats: ChatSummary[] = state.auth === "authenticated" ? state.recents.slice(0, 3) : []
  const sig = chats.map((chat) => `${chat.id}:${chat.status}:${chat.created_at ?? ""}:${chat.goal}`).join("|")
  if (sig === recentsSig) return
  recentsSig = sig
  clear(list)
  if (chats.length === 0) {
    section.hidden = true
    return
  }
  for (const chat of chats) {
    const meta = [recentsStatus(chat.status), chat.created_at ? relativeTime(chat.created_at) : ""].filter(Boolean).join(" · ")
    list.append(
      el("li", undefined, [
        el("a", { class: "recent-link", href: `#/chat/${encodeURIComponent(chat.id)}` }, [
          el("span", { class: "recent-goal" }, [chat.goal || "—"]),
          el("span", { class: "recent-meta" }, [meta]),
        ]),
      ]),
    )
  }
  section.hidden = false
}

export function renderChatList(state: AppState): void {
  renderRecents(state)
}
