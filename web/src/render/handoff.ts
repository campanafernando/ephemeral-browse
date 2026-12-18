import { clear, el } from "../dom"
import { domainOf, formatDateTime, relativeTime } from "../format"
import { msg } from "../i18n"
import type { AppState, Handoff } from "../state"

export function handoffKindLabel(kind: string | null | undefined): string {
  switch ((kind ?? "").toLowerCase()) {
    case "2fa":
      return msg("handoff.kind.2fa")
    case "captcha":
      return msg("handoff.kind.captcha")
    case "login":
      return msg("handoff.kind.login")
    case "consent":
      return msg("handoff.kind.consent")
    default:
      return msg("handoff.kind.generic")
  }
}

export function handoffReasonText(kind: string | null | undefined, reason: string | null | undefined): string {
  const trimmed = (reason ?? "").trim()
  if (trimmed) return trimmed
  switch ((kind ?? "").toLowerCase()) {
    case "2fa":
      return msg("handoff.reason.2fa")
    case "captcha":
      return msg("handoff.reason.captcha")
    case "login":
      return msg("handoff.reason.login")
    case "consent":
      return msg("handoff.reason.consent")
    default:
      return msg("handoff.reason.generic")
  }
}

function handoffStateLabel(state: string): string {
  switch (state) {
    case "taken":
      return msg("handoff.state.taken")
    case "returned":
      return msg("handoff.state.returned")
    case "declined":
      return msg("handoff.state.declined")
    case "expired":
      return msg("handoff.state.expired")
    default:
      return "—"
  }
}

function safePath(value: string | null | undefined): string {
  if (typeof value !== "string" || !value.startsWith("/") || value.startsWith("//")) return "/"
  if (value.includes("\\") || /[\u0000-\u001f\u007f\s]/.test(value)) return "/"
  return value
}

let handoffSig = ""
let takeoverSig = ""

function validDateTime(iso: string | null | undefined): string | null {
  if (!iso) return null
  const value = formatDateTime(iso)
  return value === "—" ? null : value
}

export function renderTakeoverBanner(state: AppState): void {
  const root = document.getElementById("takeover-banner")
  if (!root) return
  const takeovers = state.takeovers
  const sig = JSON.stringify({
    takeovers: takeovers.map((item) => [item.id, item.chat_id, item.agent_id, item.agent_index, item.origin, item.kind]),
    action: state.ui.handoffAction,
    error: state.ui.handoffCardError,
  })
  if (sig === takeoverSig) return
  takeoverSig = sig
  clear(root)
  if (takeovers.length === 0) {
    root.hidden = true
    return
  }
  root.hidden = false
  for (const item of takeovers) {
    const domain = domainOf(item.origin) || msg("handoff.fallbackOrigin")
    const agentLabel = item.agent_index !== null ? msg("handoff.agent", { n: item.agent_index }) : item.agent_id || "—"
    const row = el("div", { class: "takeover-item", "data-handoff-id": item.id })
    const text = el("div", undefined, [
      el("p", { class: "takeover-title" }, [msg("takeover.title")]),
      el("p", { class: "meta" }, [`${domain} · ${agentLabel} · ${msg("takeover.paused")}`]),
    ])
    const busy = state.ui.handoffAction?.id === item.id && state.ui.handoffAction.action === "return"
    const button = el(
      "button",
      { class: "btn btn-primary btn-small", type: "button", "data-action": "handoff-return", "data-handoff-id": item.id },
      [busy ? msg("takeover.returning") : msg("action.return")],
    )
    button.disabled = state.ui.handoffAction !== null
    row.append(text, button)
    if (state.ui.handoffCardError && state.ui.handoffCardError.id === item.id) {
      row.append(el("p", { class: "inline-error", role: "alert" }, [state.ui.handoffCardError.message]))
    }
    root.append(row)
  }
}

export function renderHandoffScreen(state: AppState): void {
  const back = document.getElementById("back-to-chat")
  if (back instanceof HTMLAnchorElement) {
    const href = state.activeChat ? `#/chat/${encodeURIComponent(state.activeChat.id)}` : "#/"
    if (back.getAttribute("href") !== href) back.setAttribute("href", href)
  }
  const root = document.getElementById("handoff-list")
  if (!root) return

  const pending = state.handoffs.filter((item) => item.state === "pending")
  const recent = state.handoffs.filter((item) => item.state !== "pending")
  const activeId =
    state.ui.activeHandoffId && pending.some((item) => item.id === state.ui.activeHandoffId)
      ? state.ui.activeHandoffId
      : pending[0]?.id ?? null
  const active = pending.find((item) => item.id === activeId) ?? null
  const waiting = pending.filter((item) => item.id !== activeId)

  const sig = JSON.stringify({
    loaded: state.handoffsLoaded,
    error: state.handoffsError,
    pending: pending.map((item) => [
      item.id,
      item.state,
      item.origin,
      item.kind,
      item.reason,
      item.activity,
      item.steps_done,
      item.step_failed,
      item.what_agent_tried,
      item.agent_index,
      item.agent_id,
      item.chat_id,
      item.expires_at,
      item.reported_at,
      item.acknowledged_at,
      item.actions,
    ]),
    recent: recent.map((item) => [item.id, item.state, item.origin, item.agent_index, item.agent_id, item.kind]),
    activeId,
    action: state.ui.handoffAction,
    cardError: state.ui.handoffCardError,
    notice: state.ui.handoffNotice,
    browserLink: state.ui.browserLink,
    takeover: state.capabilities.handoff_takeover,
  })
  if (sig === handoffSig) return
  handoffSig = sig
  clear(root)

  if (state.ui.handoffNotice) {
    const p = el("p", { class: "notice" }, [state.ui.handoffNotice])
    if (state.ui.browserLink) {
      p.append(" ", el("a", { href: safePath(state.ui.browserLink), target: "_blank", rel: "noopener noreferrer" }, [msg("handoff.openBrowser")]))
    }
    root.append(p)
  }

  if (!state.handoffsLoaded) {
    if (state.handoffsError) {
      root.append(el("p", { class: "inline-error", role: "alert" }, [state.handoffsError]))
      root.append(
        el("button", { class: "btn btn-secondary btn-small", type: "button", "data-action": "retry-handoffs" }, [
          msg("action.retry"),
        ]),
      )
    } else {
      root.append(el("p", { class: "meta" }, [msg("handoff.loading")]))
    }
    return
  }

  if (pending.length > 0 && active) {
    root.append(el("h2", { class: "handoff-section-title" }, [msg("handoff.pendingTitle", { n: pending.length })]))
    const cardAttrs: Record<string, string | boolean> = {
      class: "handoff-card",
      "data-handoff-id": active.id,
    }
    if (state.ui.handoffAction?.id === active.id) cardAttrs["aria-busy"] = "true"
    const card = el("article", cardAttrs)
    const originDomain = domainOf(active.origin) || msg("handoff.fallbackOrigin")
    const agentLabel = active.agent_index !== null ? msg("handoff.agent", { n: active.agent_index }) : active.agent_id || "—"
    card.append(el("h3", undefined, [`${originDomain} · ${agentLabel}`]))
    card.append(el("p", { class: "handoff-kind" }, [handoffKindLabel(active.kind)]))

    const ledger = el("div", { class: "handoff-ledger" })
    const tried = (active.what_agent_tried ?? "").trim()
    if (tried) {
      ledger.append(el("h4", { class: "handoff-ledger-title" }, [msg("handoff.ledgerTitle")]))
      ledger.append(el("p", { class: "handoff-tried" }, [tried]))
    }
    if (active.steps_done.length > 0) {
      ledger.append(el("h4", { class: "handoff-ledger-title" }, [msg("handoff.stepsDoneTitle")]))
      const steps = el("ol", { class: "handoff-steps" })
      for (const step of active.steps_done) steps.append(el("li", undefined, [step]))
      ledger.append(steps)
    } else if (active.steps_done_count > 0) {
      ledger.append(el("h4", { class: "handoff-ledger-title" }, [msg("handoff.stepsDoneTitle")]))
      ledger.append(
        el("p", { class: "handoff-tried" }, [
          active.steps_done_count === 1
            ? msg("handoff.stepsCountOne")
            : msg("handoff.stepsCountMany", { n: active.steps_done_count }),
        ]),
      )
    }
    const failedStep = (active.step_failed ?? "").trim()
    if (failedStep) {
      ledger.append(el("h4", { class: "handoff-ledger-title" }, [msg("handoff.stepFailedTitle")]))
      ledger.append(el("p", { class: "handoff-step-failed" }, [failedStep]))
    }
    if (ledger.firstChild) card.append(ledger)

    card.append(el("p", { class: "handoff-reason" }, [handoffReasonText(active.kind, active.reason)]))
    card.append(el("p", { class: "handoff-context" }, [msg("handoff.stopped")]))
    const dl = el("dl", { class: "handoff-detail" })
    const addDetail = (label: string, value: string) => {
      dl.append(el("div", undefined, [el("dt", undefined, [label]), el("dd", undefined, [value])]))
    }
    const activity = (active.activity ?? "").trim()
    if (activity) addDetail(msg("handoff.activityLabel"), activity)
    if (active.reported_at) {
      const rel = relativeTime(active.reported_at)
      if (rel !== "—") addDetail(msg("handoff.reportedLabel"), rel)
    }
    if (active.acknowledged_at) {
      const ack = validDateTime(active.acknowledged_at)
      if (ack) addDetail(msg("handoff.ackLabel"), ack)
    }
    const expires = validDateTime(active.expires_at)
    if (expires) addDetail(msg("handoff.expiresLabel"), expires)
    if (dl.firstChild) card.append(dl)
    if (state.ui.handoffCardError && state.ui.handoffCardError.id === active.id) {
      card.append(el("p", { class: "inline-error", role: "alert" }, [state.ui.handoffCardError.message]))
    }
    const takeover = state.capabilities.handoff_takeover === true
    const allowed = active.actions.filter((key) => key === "take" || key === "return" || key === "decline")
    if (takeover && allowed.length > 0) {
      const actions = el("div", { class: "handoff-actions" })
      const order: Array<{ key: "take" | "return" | "decline"; action: string; label: string; cls: string }> = [
        { key: "take", action: "handoff-take", label: msg("action.take"), cls: "btn btn-primary" },
        { key: "return", action: "handoff-return", label: msg("action.return"), cls: "btn btn-secondary" },
        { key: "decline", action: "handoff-decline", label: msg("action.decline"), cls: "btn btn-quiet" },
      ]
      for (const item of order) {
        if (!allowed.includes(item.key)) continue
        const button = el(
          "button",
          { type: "button", class: item.cls, "data-action": item.action, "data-handoff-id": active.id },
          [item.label],
        )
        if (state.ui.handoffAction?.id === active.id) button.disabled = true
        actions.append(button)
      }
      card.append(actions)
    } else {
      card.append(el("p", { class: "meta" }, [msg("handoff.unavailableActions")]))
    }
    root.append(card)
  }

  if (waiting.length > 0) {
    root.append(el("h2", { class: "handoff-section-title" }, [msg("handoff.waitingTitle", { n: waiting.length })]))
    const ul = el("ul", { class: "handoff-waiting" })
    for (const item of waiting) {
      const domain = domainOf(item.origin) || msg("handoff.fallbackOrigin")
      const label = [
        domain,
        item.agent_index !== null ? msg("handoff.agent", { n: item.agent_index }) : item.agent_id,
        handoffKindLabel(item.kind),
      ]
        .filter(Boolean)
        .join(" · ")
      ul.append(
        el("li", undefined, [
          el("span", { class: "handoff-waiting-text" }, [label]),
          el("button", { class: "btn btn-secondary btn-small", type: "button", "data-action": "select-handoff", "data-handoff-id": item.id }, [
            msg("action.view"),
          ]),
        ]),
      )
    }
    root.append(ul)
  }

  if (pending.length === 0) {
    root.append(
      el("div", { class: "handoff-empty" }, [
        el("p", undefined, [msg("handoff.empty")]),
        el("a", { class: "btn btn-secondary", href: "#/" }, [msg("handoff.backAction")]),
      ]),
    )
  }

  if (recent.length > 0) {
    root.append(el("h2", { class: "handoff-section-title" }, [msg("handoff.recentTitle", { n: recent.length })]))
    const ul = el("ul", { class: "handoff-waiting" })
    for (const item of recent) {
      const domain = domainOf(item.origin) || msg("handoff.fallbackOrigin")
      const label = [
        domain,
        item.agent_index !== null ? msg("handoff.agent", { n: item.agent_index }) : item.agent_id,
      ]
        .filter(Boolean)
        .join(" · ")
      ul.append(
        el("li", undefined, [
          el("span", { class: "handoff-waiting-text" }, [label]),
          el("span", { class: "handoff-state" }, [handoffStateLabel(item.state)]),
        ]),
      )
    }
    root.append(ul)
  }
}

export function resetHandoffCache(): void {
  handoffSig = ""
}

export function pendingHandoffCount(handoffs: Handoff[]): number {
  return handoffs.filter((item) => item.state === "pending").length
}
