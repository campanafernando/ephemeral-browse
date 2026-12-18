import { clear, el, setHidden, setText } from "../dom"
import { msg } from "../i18n"
import type { AppState } from "../state"

let bannerSig = ""
let composerErrorSig = ""
let chatErrorSig = ""

export function announce(message: string): void {
  const live = document.getElementById("live")
  if (!live) return
  if (live.textContent === message) live.textContent = ""
  live.textContent = message
}

export function renderBanner(state: AppState): void {
  const banner = document.getElementById("banner")
  if (!banner) return
  let kind: "login" | "offline" | "error" | null = null
  let text = ""
  if (state.auth === "unauthenticated") {
    kind = "login"
    text = msg("banner.login")
  } else if (state.ui.offline || state.auth === "offline") {
    kind = "offline"
    text = msg("banner.offline")
  } else if (state.auth === "error") {
    kind = "error"
    text = state.bootError || msg("banner.error")
  }
  const sig = kind ? `${kind}|${text}` : ""
  if (sig === bannerSig) return
  bannerSig = sig
  clear(banner)
  if (!kind) {
    banner.hidden = true
    return
  }
  banner.hidden = false
  banner.append(el("p", undefined, [text]))
  if (kind === "login") {
    banner.append(el("a", { class: "btn btn-primary btn-small", href: "/login?next=/ui/" }, [msg("banner.loginAction")]))
  } else {
    banner.append(
      el("button", { class: "btn btn-secondary btn-small", type: "button", "data-action": "retry-connection" }, [
        msg("banner.offlineRetry"),
      ]),
    )
  }
}

export function renderComposerFeedback(state: AppState): void {
  const error = document.getElementById("composer-error")
  if (!error) return
  const message = state.ui.composerError
  const chatId = state.ui.composerErrorChatId
  const sig = message ? `${message}|${chatId ?? ""}` : ""
  if (sig === composerErrorSig) return
  composerErrorSig = sig
  clear(error)
  if (!message) {
    error.hidden = true
    return
  }
  error.hidden = false
  error.append(document.createTextNode(message))
  if (chatId) {
    error.append(
      el("a", { href: `#/chat/${encodeURIComponent(chatId)}` }, [msg("chat.openActive")]),
    )
  }
}

export function renderChatError(state: AppState): void {
  const box = document.getElementById("chat-error")
  if (!box) return
  const message = state.ui.chatError
  const sig = message ? `${message}|${state.ui.chatErrorAction ?? ""}` : ""
  if (sig === chatErrorSig) return
  chatErrorSig = sig
  clear(box)
  if (!message) {
    box.hidden = true
    return
  }
  box.hidden = false
  box.append(el("p", undefined, [message]))
  if (state.ui.chatErrorAction === "retry-load") {
    box.append(
      el("button", { class: "btn btn-secondary btn-small", type: "button", "data-action": "retry-load-chat" }, [
        msg("chat.loadRetry"),
      ]),
    )
  }
}

export function setBannerHidden(): void {
  const banner = document.getElementById("banner")
  if (!banner) return
  clear(banner)
  banner.hidden = true
  bannerSig = ""
}

export function clearComposerErrorDom(): void {
  const error = document.getElementById("composer-error")
  if (!error) return
  clear(error)
  error.hidden = true
  composerErrorSig = ""
}

export function setTextValue(node: Element, value: string): void {
  setText(node, value)
}

export function setHiddenValue(node: HTMLElement, hidden: boolean): void {
  setHidden(node, hidden)
}
