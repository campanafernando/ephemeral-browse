import { byId, clear, el, setHidden, setText } from "../dom"
import { domainOf, safeHttpUrl, truncate } from "../format"
import { msg } from "../i18n"
import { renderMarkdown } from "../markdown"
import { answerDisplayText, isTerminalChat, type AppState, type Chat, type SourceRef } from "../state"
import { createRunBlock, type RunView } from "./agents"

interface ChatEntry {
  userLi: HTMLLIElement
  userText: HTMLParagraphElement
  assistantLi: HTMLLIElement
  runView: RunView
  answerBlock: HTMLDivElement
  answerSig: string
  goal: string
}

function safeSources(values: unknown): SourceRef[] {
  const result: SourceRef[] = []
  const seen = new Set<string>()
  const raw = Array.isArray(values) ? values : []
  for (const item of raw) {
    if (result.length >= 20) break
    let url: string | null = null
    let domain = ""
    let title = ""
    let id = ""
    if (typeof item === "string") {
      url = safeHttpUrl(item)
    } else if (item && typeof item === "object") {
      const record = item as Record<string, unknown>
      url = safeHttpUrl(typeof record.url === "string" ? record.url : null)
      domain = typeof record.domain === "string" ? record.domain : ""
      title = typeof record.title === "string" ? record.title : ""
      id = record.id !== undefined && record.id !== null ? String(record.id) : ""
    }
    if (!url || seen.has(url)) continue
    seen.add(url)
    result.push({
      id: id || String(result.length + 1),
      url,
      title,
      domain: domain || domainOf(url),
    })
  }
  return result
}

function sourceLabel(source: SourceRef): string {
  if (source.domain) return truncate(source.domain, 40)
  try {
    const parsed = new URL(source.url)
    const path = parsed.pathname === "/" ? "" : parsed.pathname
    return truncate(`${parsed.hostname}${path}`, 40)
  } catch {
    return truncate(source.url, 40)
  }
}

function createEntry(chat: Chat): ChatEntry {
  const userLi = el("li", { class: "turn turn-user", "data-chat-id": chat.id })
  const userLabel = el("p", { class: "turn-label" }, [msg("thread.you")])
  const userText = el("p", { class: "turn-text" }, [chat.goal])
  userLi.append(userLabel, userText)

  const assistantLi = el("li", { class: "turn turn-assistant", "data-chat-id": chat.id })
  const assistantLabel = el("p", { class: "turn-label" }, [msg("thread.assistant")])
  const runView = createRunBlock(chat.id)
  const answerBlock = el("div", { class: "answer-block", hidden: true })
  assistantLi.append(assistantLabel, runView.root, answerBlock)
  return { userLi, userText, assistantLi, runView, answerBlock, answerSig: "", goal: chat.goal }
}

function updateAnswer(entry: ChatEntry, chat: Chat, state: AppState): void {
  const active = state.activeChat?.id === chat.id
  const terminal = isTerminalChat(chat)
  const answerText = typeof chat.answer === "string" ? chat.answer : ""
  const copyText = answerDisplayText(chat)
  const agentResults = chat.agents.filter((agent) => (agent.result_excerpt ?? "").trim() !== "")
  const showAgentAnswers = chat.summary_state === "failed" && agentResults.length > 0
  const show = copyText.trim() !== "" || showAgentAnswers || terminal
  setHidden(entry.answerBlock, !show)
  if (!show) {
    entry.answerSig = ""
    return
  }
  const sources = safeSources(chat.sources)
  const sig = [
    active ? "1" : "0",
    terminal ? "1" : "0",
    chat.status,
    chat.summary_state,
    chat.cancel_requested ? "1" : "0",
    answerText,
    sources.map((source) => `${source.id}:${source.url}:${source.title}:${source.domain}`).join("\n"),
    chat.agents.map((agent) => `${agent.id}:${agent.state}:${agent.result_excerpt ?? ""}`).join("\n"),
  ].join("|")
  if (sig === entry.answerSig) return
  entry.answerSig = sig
  clear(entry.answerBlock)

  if (sources.length > 0) {
    const section = el("section", { class: "answer-sources", "aria-label": "Fontes" })
    section.append(el("h3", undefined, [msg("chat.sourcesTitle", { n: sources.length })]))
    const list = el("ul", { class: "source-list" })
    for (const source of sources) {
      const label = sourceLabel(source)
      const link = el(
        "a",
        { class: "source-chip", href: source.url, target: "_blank", rel: "noopener noreferrer" },
        [el("span", { class: "source-num", "aria-hidden": "true" }, [`[${source.id}]`]), label],
      )
      link.setAttribute("aria-label", msg("chat.sourceAria", { n: source.id, label: source.title ? `${label} — ${source.title}` : label }))
      list.append(el("li", undefined, [link]))
    }
    section.append(list)
    entry.answerBlock.append(section)
  }

  if (showAgentAnswers) {
    entry.answerBlock.append(el("p", { class: "answer-note" }, [msg("chat.summaryFailed")]))
    const section = el("section", { class: "agent-answers", "aria-label": msg("chat.agentAnswersTitle") })
    section.append(el("h3", undefined, [msg("chat.agentAnswersTitle")]))
    for (const agent of agentResults) {
      const agentNumber = agent.index > 0 ? agent.index : 0
      const item = el("article", { class: "agent-answer" })
      const label = agentNumber > 0 ? msg("chat.answerAgentLabel", { n: agentNumber }) : msg("chat.agentAnswersTitle")
      item.append(el("h4", undefined, [label]))
      const origin = domainOf(agent.origin)
      if (origin) item.append(el("p", { class: "meta" }, [origin]))
      const text = el("div", { class: "answer-text" })
      text.append(renderMarkdown(document, agent.result_excerpt ?? "", { sources }))
      item.append(text)
      section.append(item)
    }
    entry.answerBlock.append(section)
  } else if (answerText.trim() !== "") {
    if (chat.summary_state === "failed") {
      entry.answerBlock.append(el("p", { class: "answer-note" }, [msg("chat.summaryFailedOnly")]))
    }
    const text = el("div", { class: "answer-text" })
    text.append(renderMarkdown(document, answerText, { sources }))
    entry.answerBlock.append(text)
  } else if (terminal) {
    entry.answerBlock.append(el("p", { class: "answer-note" }, [msg("chat.noAnswer")]))
  }

  if (active) {
    const actions = el("div", { class: "answer-actions" })
    if (copyText.trim() !== "") {
      actions.append(
        el("button", { class: "btn btn-secondary btn-small", type: "button", "data-action": "copy-answer", "data-chat-id": chat.id }, [
          msg("chat.copy"),
        ]),
        el("button", { class: "btn btn-secondary btn-small", type: "button", "data-action": "export-answer", "data-chat-id": chat.id }, [
          msg("chat.export"),
        ]),
      )
    }
    actions.append(
      el("button", { class: "btn btn-secondary btn-small", type: "button", "data-action": "new-research" }, [
        msg("chat.newResearch"),
      ]),
    )
    entry.answerBlock.append(actions)

    if (terminal) {
      const followups = el("div", { class: "followups" })
      followups.append(el("p", { class: "followups-label" }, [msg("chat.followups")]))
      const keys = ["followup.1", "followup.2", "followup.3"] as const
      for (const key of keys) {
        const suggestion = msg(key)
        followups.append(
          el(
            "button",
            { class: "btn btn-secondary btn-small btn-pill", type: "button", "data-action": "prefill", "data-prefill": suggestion },
            [suggestion],
          ),
        )
      }
      entry.answerBlock.append(followups)
    }
  }
}

export interface ThreadView {
  render(state: AppState): void
}

export function createThreadView(): ThreadView {
  const root = byId<HTMLOListElement>("thread")
  const chatView = byId<HTMLElement>("chat-view")
  const entries = new Map<string, ChatEntry>()

  const render = (state: AppState): void => {
    chatView.classList.toggle("has-thread", state.thread.length > 0)
    const wanted = new Set(state.thread.map((chat) => chat.id))
    for (const [id, entry] of entries) {
      if (!wanted.has(id)) {
        entry.userLi.remove()
        entry.assistantLi.remove()
        entries.delete(id)
      }
    }
    if (state.thread.length === 0) {
      clear(root)
      entries.clear()
      if (state.ui.loadingChat) {
        root.append(el("li", { class: "thread-note" }, [msg("chat.loading")]))
      }
      return
    }
    const note = root.querySelector(".thread-note")
    if (note) note.remove()

    state.thread.forEach((chat, index) => {
      let entry = entries.get(chat.id)
      if (!entry) {
        entry = createEntry(chat)
        entries.set(chat.id, entry)
      }
      if (entry.goal !== chat.goal) {
        entry.goal = chat.goal
        setText(entry.userText, chat.goal)
      }
      entry.runView.update(chat, state)
      updateAnswer(entry, chat, state)

      const userAt = root.children[index * 2] ?? null
      if (userAt !== entry.userLi) root.insertBefore(entry.userLi, userAt)
      const assistantAt = root.children[index * 2 + 1] ?? null
      if (assistantAt !== entry.assistantLi) root.insertBefore(entry.assistantLi, assistantAt)
    })
  }

  return { render }
}
