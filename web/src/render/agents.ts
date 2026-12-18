import { clear, el, setAttr, setHidden, setText } from "../dom"
import { domainOf, pluralize, relativeTime, safeHttpUrl } from "../format"
import { msg } from "../i18n"
import { agentCounts, isTerminalChat, type Agent, type AppState, type Chat, type Handoff } from "../state"
import { handoffKindLabel } from "./handoff"

export function agentStatusText(agent: Agent): string {
  switch (agent.state) {
    case "queued":
      return msg("agent.queued")
    case "running": {
      const activity = (agent.activity ?? "").trim()
      return activity ? `${msg("agent.running")} · ${activity}` : msg("agent.running")
    }
    case "done":
      return msg("agent.done")
    case "failed":
      return msg("agent.failed")
    case "needs_human":
      return msg("agent.needs_human")
    case "cancelled":
      return msg("agent.cancelled")
    default:
      return msg("agent.unknown")
  }
}

export function runSummaryText(chat: Chat): string {
  const counts = agentCounts(chat.agents)
  if (chat.cancel_requested && !isTerminalChat(chat)) return msg("run.interrupting")
  if (!isTerminalChat(chat)) {
    if (counts.running === 0 && counts.queued === 0) return msg("run.starting")
    const parts: string[] = []
    if (counts.running > 0) {
      parts.push(pluralize(counts.running, msg("run.agentActiveOne"), msg("run.agentActiveMany")))
    }
    if (counts.queued > 0) parts.push(msg("run.queued", { n: counts.queued }))
    return parts.join(" · ")
  }
  if (chat.status === "cancelled" || chat.status === "stopped") {
    return counts.done > 0 ? msg("run.cancelledWith", { done: counts.done, total: counts.total }) : msg("run.cancelled")
  }
  if (chat.status === "failed" && counts.done === 0) return msg("run.failed")
  const unit = counts.total === 1 ? msg("run.unitOne") : msg("run.unitMany")
  const parts = [msg("run.donePrefix"), `${counts.total} ${unit}`]
  if (counts.failed > 0) parts.push(pluralize(counts.failed, msg("run.failedOne"), msg("run.failedMany")))
  return parts.join(" · ")
}

function sanitizeId(value: string): string {
  return value.replace(/[^a-zA-Z0-9_-]/g, "") || "x"
}

interface AgentRowView {
  li: HTMLLIElement
  name: HTMLSpanElement
  origin: HTMLSpanElement
  status: HTMLSpanElement
  toggle: HTMLButtonElement
  detail: HTMLDivElement
  detailList: HTMLDListElement
  retry: HTMLButtonElement
  handoffLink: HTMLAnchorElement
  detailKey: string
}

export interface RunView {
  root: HTMLElement
  update(chat: Chat, state: AppState): void
}

function findHandoff(state: AppState, chatId: string, agent: Agent): Handoff | undefined {
  if (agent.handoff_id) {
    const direct = state.handoffs.find((item) => item.id === agent.handoff_id)
    if (direct) return direct
  }
  return (
    state.handoffs.find((item) => item.chat_id === chatId && item.agent_id === agent.id && item.state === "pending") ??
    state.handoffs.find((item) => item.chat_id === chatId && item.agent_id === agent.id)
  )
}

function takeoverFor(state: AppState, chatId: string, agent: Agent): Handoff | null {
  const candidates: Handoff[] = []
  if (agent.handoff_id) {
    const byId = state.handoffs.find((item) => item.id === agent.handoff_id)
    if (byId) candidates.push(byId)
  }
  for (const item of state.handoffs) {
    if (item.chat_id === chatId && item.agent_id === agent.id) candidates.push(item)
  }
  for (const item of state.takeovers) {
    if (item.chat_id === chatId && item.agent_id === agent.id) candidates.push(item)
  }
  return candidates.find((item) => item.state === "taken") ?? null
}

export function createRunBlock(chatId: string): RunView {
  const root = el("section", { class: "run-block", "aria-label": "Agentes da pesquisa" })
  const summary = el("p", { class: "run-summary" })
  const stop = el(
    "button",
    { class: "btn btn-secondary btn-small", type: "button", "data-action": "stop-chat", "data-chat-id": chatId },
    [msg("action.stop")],
  )
  const head = el("div", { class: "run-head" }, [summary, stop])
  const list = el("ol", { class: "agent-rows", "aria-label": "Agentes", "aria-busy": "false" })
  const inline = el("div", { class: "inline-handoffs", hidden: true })
  root.append(head, list, inline)

  const rows = new Map<string, AgentRowView>()
  let inlineSig = ""

  const makeRow = (agent: Agent): AgentRowView => {
    const detailId = `agent-detail-${sanitizeId(chatId)}-${sanitizeId(agent.id)}`
    const dot = el("span", { class: "status-dot", "aria-hidden": "true" })
    const name = el("span", { class: "agent-name" })
    const origin = el("span", { class: "agent-origin" })
    const status = el("span", { class: "agent-status" })
    const chev = el("span", { class: "chev", "aria-hidden": "true" })
    const toggle = el(
      "button",
      {
        class: "agent-toggle",
        type: "button",
        "data-action": "toggle-agent",
        "data-chat-id": chatId,
        "data-agent-id": agent.id,
        "aria-expanded": "false",
        "aria-controls": detailId,
      },
      [dot, name, origin, status, chev],
    )
    const retry = el(
      "button",
      {
        class: "btn btn-secondary btn-small",
        type: "button",
        "data-action": "retry-agent",
        "data-chat-id": chatId,
        "data-agent-id": agent.id,
      },
      [msg("action.retry")],
    )
    const handoffLink = el("a", { class: "btn btn-secondary btn-small", href: "#/handoff" }, [msg("action.seeHandoff")])
    const detailList = el("dl")
    const detail = el("div", { class: "agent-detail", id: detailId, hidden: true }, [detailList])
    const li = el("li", { class: "agent-row", "data-agent-id": agent.id }, [toggle, retry, handoffLink, detail])
    return { li, name, origin, status, toggle, detail, detailList, retry, handoffLink, detailKey: "" }
  }

  const updateDetail = (row: AgentRowView, agent: Agent, taken: boolean): void => {
    clear(row.detailList)
    const add = (term: string, value: string, cls?: string) => {
      row.detailList.append(
        el("dt", undefined, [term]),
        el("dd", cls ? { class: cls } : undefined, [value]),
      )
    }
    add(msg("agent.detailState"), taken ? msg("agent.taken") : agentStatusText(agent))
    if (taken) {
      add(msg("agent.detailActivity"), msg("agent.takenDetail"))
    } else {
      const activity = (agent.activity ?? "").trim()
      if (activity) add(msg("agent.detailActivity"), activity)
    }
    const origin = safeHttpUrl(agent.origin)
    if (origin) add(msg("agent.detailOrigin"), origin)
    if (agent.started_at) {
      const started = relativeTime(agent.started_at)
      if (started !== "—") add(msg("agent.detailStarted"), started)
    }
    if (!taken) {
      const excerpt = (agent.result_excerpt ?? "").trim()
      if (excerpt) add(msg("agent.detailResult"), excerpt)
      const error = (agent.error ?? "").trim()
      if (error) add(msg("agent.detailError"), error, "inline-error")
    }
  }

  const renderInlineHandoffs = (chat: Chat, state: AppState): void => {
    const needed = chat.agents.filter((agent) => agent.state === "needs_human" && !takeoverFor(state, chat.id, agent))
    const sig = needed
      .map((agent) => {
        const handoff = findHandoff(state, chat.id, agent)
        return [agent.id, agent.handoff_id ?? "", handoff?.id ?? "", handoff?.kind ?? "", handoff?.origin ?? ""].join(":")
      })
      .join("|")
    if (sig === inlineSig) return
    inlineSig = sig
    clear(inline)
    if (needed.length === 0) {
      inline.hidden = true
      return
    }
    inline.hidden = false
    for (const agent of needed) {
      const handoff = findHandoff(state, chat.id, agent)
      const originDomain = domainOf(handoff?.origin ?? agent.origin) || msg("handoff.fallbackOrigin")
      const kind = handoffKindLabel(handoff?.kind ?? "generic")
      inline.append(
        el("div", { class: "inline-handoff" }, [
          el("p", undefined, [msg("handoff.helpRequested", { origin: originDomain, kind })]),
          el("a", { class: "btn btn-secondary btn-small", href: "#/handoff" }, [msg("action.viewHandoff")]),
        ]),
      )
    }
  }

  const update = (chat: Chat, state: AppState): void => {
    const agents = chat.agents
    const terminal = isTerminalChat(chat)
    setText(summary, runSummaryText(chat))
    const showStop = !terminal && state.capabilities.stop !== false
    setHidden(stop, !showStop)
    stop.disabled = state.ui.stopping || chat.cancel_requested === true
    setText(stop, state.ui.stopping || chat.cancel_requested ? msg("action.stopping") : msg("action.stop"))
    setAttr(list, "aria-busy", terminal ? "false" : "true")

    const wanted = new Set(agents.map((agent) => agent.id))
    for (const [id, row] of rows) {
      if (!wanted.has(id)) {
        row.li.remove()
        rows.delete(id)
      }
    }

    agents.forEach((agent, index) => {
      let row = rows.get(agent.id)
      if (!row) {
        row = makeRow(agent)
        rows.set(agent.id, row)
      }
      const agentNumber = agent.index > 0 ? agent.index : index + 1
      const expanded = state.ui.expandedAgents[`${chat.id}:${agent.id}`] === true
      const taken = takeoverFor(state, chat.id, agent) !== null
      setAttr(row.li, "data-state", taken ? "taken" : agent.state)
      setText(row.name, msg("agent.name", { n: agentNumber }))
      const domain = domainOf(agent.origin)
      if (domain) {
        setText(row.origin, domain)
        row.origin.hidden = false
      } else {
        setText(row.origin, "")
        row.origin.hidden = true
      }
      setText(row.status, taken ? msg("agent.taken") : agentStatusText(agent))
      setAttr(row.toggle, "aria-expanded", expanded ? "true" : "false")
      setHidden(row.detail, !expanded)

      const showRetry = agent.state === "failed" && state.capabilities.retry === true && chat.status !== "cancelled" && !taken
      setHidden(row.retry, !showRetry)
      if (showRetry) {
        const retrying = state.ui.retryingAgentId === agent.id
        row.retry.disabled = state.ui.retryingAgentId !== null
        setText(row.retry, retrying ? msg("action.retrying") : msg("action.retry"))
        setAttr(row.retry, "aria-label", msg("agent.retryLabel", { n: agentNumber }))
      }
      setHidden(row.handoffLink, agent.state !== "needs_human" || taken)

      const detailKey = [
        agent.state,
        taken ? "taken" : "",
        agent.activity ?? "",
        agent.origin ?? "",
        agent.result_excerpt ?? "",
        agent.error ?? "",
        agent.started_at ?? "",
        agent.index,
      ].join("|")
      if (row.detailKey !== detailKey) {
        row.detailKey = detailKey
        updateDetail(row, agent, taken)
      }

      const at = list.children[index] ?? null
      if (at !== row.li) list.insertBefore(row.li, at)
    })

    renderInlineHandoffs(chat, state)
  }

  return { root, update }
}
