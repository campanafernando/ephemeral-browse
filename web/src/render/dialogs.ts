import { ApiError } from "../api"
import { byId, clear, el, setAttr, setHidden, setText } from "../dom"
import { formatDateTime, originOf, relativeTime, safeHttpUrl } from "../format"
import { messageForCode, msg } from "../i18n"
import type { AppState, ThemePref } from "../state"

export interface DialogHandlers {
  saveKey(apiKey: string): Promise<void>
  deleteKey(): Promise<void>
  logout(): Promise<void>
  loadVault(): Promise<void>
  onThemeChange(theme: ThemePref): void
  onKeyDialogClosed(): void
}

export interface DialogsApi {
  sync(state: AppState): void
  openProfile(trigger?: HTMLElement | null): void
  openKey(mode: "connect" | "replace", trigger?: HTMLElement | null): void
  openVault(trigger?: HTMLElement | null): void
}

function errorMessage(error: unknown): string {
  if (error instanceof ApiError) return messageForCode(error.code, error.status)
  return msg("error.generic")
}

export function initDialogs(handlers: DialogHandlers): DialogsApi {
  const profileDialog = byId<HTMLDialogElement>("profile-dialog")
  const keyDialog = byId<HTMLDialogElement>("key-dialog")
  const vaultDialog = byId<HTMLDialogElement>("vault-dialog")
  const profileButton = byId<HTMLButtonElement>("profile-button")
  const profileKeyDot = byId<HTMLElement>("profile-key-dot")
  const profileKeyText = byId<HTMLElement>("profile-key-text")
  const profileKeyActions = byId<HTMLElement>("profile-key-actions")
  const profileVaultRow = byId<HTMLElement>("profile-vault-row")
  const profileSessionText = byId<HTMLElement>("profile-session-text")
  const profileErrorEl = byId<HTMLElement>("profile-error")
  const logoutButton = byId<HTMLButtonElement>("logout-button")
  const loginLink = byId<HTMLAnchorElement>("login-link")
  const themeInputs: Array<[ThemePref, HTMLInputElement]> = [
    ["system", byId<HTMLInputElement>("theme-system")],
    ["light", byId<HTMLInputElement>("theme-light")],
    ["dark", byId<HTMLInputElement>("theme-dark")],
  ]
  const keyForm = byId<HTMLFormElement>("key-form")
  const keyTitle = byId<HTMLElement>("key-title")
  const keyInput = byId<HTMLInputElement>("api-key")
  const keyError = byId<HTMLElement>("key-error")
  const keySubmit = byId<HTMLButtonElement>("key-submit")
  const vaultContent = byId<HTMLElement>("vault-content")

  let lastState: AppState | null = null
  let profileTrigger: HTMLElement | null = null
  let keyTrigger: HTMLElement | null = null
  let vaultTrigger: HTMLElement | null = null
  let keySaved = false
  let keyBusy = false
  let confirmingRemove = false
  let removingKey = false
  let loggingOut = false
  let profileError: string | null = null
  let profileActionsSig = ""
  let vaultSig = ""

  const setProfileError = (message: string | null): void => {
    profileError = message
    setText(profileErrorEl, message ?? "")
    setHidden(profileErrorEl, !message)
  }

  const setKeyError = (message: string | null): void => {
    setText(keyError, message ?? "")
    setHidden(keyError, !message)
  }

  const restoreFocus = (trigger: HTMLElement | null): void => {
    if (!trigger) return
    const focusTrigger = () => {
      if (document.contains(trigger)) trigger.focus()
    }
    focusTrigger()
    setTimeout(focusTrigger, 0)
  }

  const renderProfile = (state: AppState | null): void => {
    if (!state) return
    const authenticated = state.auth === "authenticated"
    const configured = state.apiKey.configured

    profileKeyDot.classList.remove("dot-ok", "dot-attention")
    let statusText = msg("profile.keyChecking")
    let mode: "loading" | "login" | "connected" | "confirm" | "disconnected" = "loading"
    if (state.auth === "loading") {
      statusText = msg("profile.keyChecking")
      mode = "loading"
    } else if (state.auth === "unauthenticated") {
      statusText = msg("profile.keyLogin")
      mode = "login"
    } else if (configured) {
      statusText = state.apiKey.updated_at
        ? msg("profile.keyConnectedAt", { when: formatDateTime(state.apiKey.updated_at) })
        : msg("profile.keyConnected")
      profileKeyDot.classList.add("dot-ok")
      mode = confirmingRemove ? "confirm" : "connected"
    } else {
      statusText = msg("profile.keyDisconnected")
      profileKeyDot.classList.add("dot-attention")
      mode = "disconnected"
    }
    setText(profileKeyText, statusText)

    const actionsSig = `${mode}|${removingKey ? "1" : "0"}`
    if (actionsSig !== profileActionsSig) {
      profileActionsSig = actionsSig
      clear(profileKeyActions)
      if (mode === "connected") {
        profileKeyActions.append(
          el("button", { class: "btn btn-secondary", type: "button", "data-dialog-action": "replace-key" }, [
            msg("action.replace"),
          ]),
          el("button", { class: "btn btn-quiet", type: "button", "data-dialog-action": "ask-remove-key" }, [
            msg("action.remove"),
          ]),
        )
      } else if (mode === "confirm") {
        profileKeyActions.append(el("p", { class: "meta" }, [msg("profile.keyRemoveConfirm")]))
        const confirmButton = el(
          "button",
          { class: "btn btn-danger", type: "button", "data-dialog-action": "confirm-remove-key" },
          [msg("action.confirmRemove")],
        )
        confirmButton.disabled = removingKey
        const cancelButton = el(
          "button",
          { class: "btn btn-secondary", type: "button", "data-dialog-action": "cancel-remove-key" },
          [msg("action.cancel")],
        )
        cancelButton.disabled = removingKey
        profileKeyActions.append(confirmButton, cancelButton)
      } else if (mode === "disconnected") {
        profileKeyActions.append(
          el("button", { class: "btn btn-primary", type: "button", "data-dialog-action": "connect-key" }, [
            msg("action.connect"),
          ]),
        )
      }
    }

    for (const [value, input] of themeInputs) {
      const checked = state.ui.theme === value
      if (input.checked !== checked) input.checked = checked
    }

    setHidden(profileVaultRow, !(authenticated && state.capabilities.vault_read === true))

    let sessionText = msg("profile.sessionDisconnected")
    if (state.auth === "authenticated") {
      sessionText = msg("profile.sessionConnected", { name: state.profile?.label || "Operador" })
    } else if (state.auth === "loading") {
      sessionText = msg("profile.sessionLoading")
    } else if (state.auth === "offline" || state.auth === "error") {
      sessionText = msg("banner.offline")
    }
    setText(profileSessionText, sessionText)

    setHidden(logoutButton, !authenticated)
    logoutButton.disabled = loggingOut
    setText(logoutButton, loggingOut ? msg("profile.loggingOut") : msg("profile.logout"))
    setHidden(loginLink, state.auth !== "unauthenticated")

    setText(profileErrorEl, profileError ?? "")
    setHidden(profileErrorEl, !profileError)
  }

  const renderVault = (state: AppState | null): void => {
    if (!state) return
    const vault = state.ui.vault
    const sig = JSON.stringify({
      status: vault.status,
      error: vault.error,
      secrets: vault.secrets.map((secret) => [
        secret.ref,
        secret.service,
        secret.field,
        secret.origin,
        secret.updated_at,
        secret.version,
      ]),
    })
    if (sig === vaultSig) return
    vaultSig = sig
    clear(vaultContent)
    setAttr(vaultContent, "aria-busy", vault.status === "loading" ? "true" : "false")
    if (vault.status === "loading" || vault.status === "idle") {
      vaultContent.append(el("p", { class: "vault-empty" }, [msg("vault.loading")]))
      return
    }
    if (vault.status === "error") {
      vaultContent.append(el("p", { class: "inline-error", role: "alert" }, [vault.error || msg("vault.error")]))
      vaultContent.append(
        el("button", { class: "btn btn-secondary btn-small", type: "button", "data-dialog-action": "retry-vault" }, [
          msg("vault.retry"),
        ]),
      )
      return
    }
    if (vault.secrets.length === 0) {
      vaultContent.append(el("p", { class: "vault-empty" }, [msg("vault.empty")]))
      return
    }
    const list = el("ul", { class: "vault-list" })
    for (const secret of vault.secrets) {
      const item = el("li", { class: "vault-item" })
      item.append(el("code", undefined, [secret.ref]))
      const serviceLine = [secret.service, secret.field].filter(Boolean).join(" · ")
      if (serviceLine) item.append(el("p", undefined, [serviceLine]))
      const origin = safeHttpUrl(secret.origin)
      if (origin) item.append(el("p", undefined, [originOf(origin) || origin]))
      const meta = [
        secret.updated_at ? relativeTime(secret.updated_at) : "",
        secret.version !== null ? `v${secret.version}` : "",
      ]
        .filter(Boolean)
        .join(" · ")
      if (meta) item.append(el("p", undefined, [meta]))
      list.append(item)
    }
    vaultContent.append(list)
  }

  const openKey = (mode: "connect" | "replace", trigger?: HTMLElement | null): void => {
    if (keyBusy) return
    keyTrigger = trigger ?? (document.activeElement instanceof HTMLElement ? document.activeElement : null)
    keySaved = false
    setText(keyTitle, msg(mode === "replace" ? "key.titleReplace" : "key.titleConnect"))
    keyInput.value = ""
    setKeyError(null)
    keySubmit.disabled = false
    setText(keySubmit, msg("key.save"))
    if (!keyDialog.open) keyDialog.showModal()
    keyInput.focus()
  }

  const openProfile = (trigger?: HTMLElement | null): void => {
    if (profileDialog.open) {
      renderProfile(lastState)
      return
    }
    profileTrigger = trigger ?? (document.activeElement instanceof HTMLElement ? document.activeElement : profileButton)
    confirmingRemove = false
    setProfileError(null)
    renderProfile(lastState)
    profileDialog.showModal()
    profileButton.setAttribute("aria-expanded", "true")
  }

  const openVault = (trigger?: HTMLElement | null): void => {
    vaultTrigger = trigger ?? (document.activeElement instanceof HTMLElement ? document.activeElement : null)
    void handlers.loadVault()
    if (!vaultDialog.open) vaultDialog.showModal()
  }

  const submitKey = async (): Promise<void> => {
    if (keyBusy) return
    const value = keyInput.value
    if (!value.trim()) {
      setKeyError(msg("error.emptyKey"))
      keyInput.focus()
      return
    }
    keyBusy = true
    keySubmit.disabled = true
    setText(keySubmit, msg("action.saving"))
    setKeyError(null)
    try {
      await handlers.saveKey(value)
    } catch (error) {
      keyBusy = false
      keySubmit.disabled = false
      setText(keySubmit, msg("key.save"))
      setKeyError(errorMessage(error))
      keyInput.focus()
      return
    }
    keyBusy = false
    keySubmit.disabled = false
    setText(keySubmit, msg("key.save"))
    keySaved = true
    keyInput.value = ""
    if (keyDialog.open) keyDialog.close()
  }

  const removeKey = async (): Promise<void> => {
    if (removingKey) return
    removingKey = true
    setProfileError(null)
    renderProfile(lastState)
    try {
      await handlers.deleteKey()
      confirmingRemove = false
    } catch (error) {
      setProfileError(errorMessage(error))
    } finally {
      removingKey = false
      renderProfile(lastState)
    }
  }

  const doLogout = async (): Promise<void> => {
    if (loggingOut) return
    loggingOut = true
    setProfileError(null)
    renderProfile(lastState)
    try {
      await handlers.logout()
    } catch (error) {
      loggingOut = false
      setProfileError(errorMessage(error))
      renderProfile(lastState)
    }
  }

  for (const dialog of [profileDialog, keyDialog, vaultDialog]) {
    dialog.addEventListener("click", (event) => {
      const target = event.target instanceof Element ? event.target.closest<HTMLElement>("[data-close-dialog]") : null
      if (target) dialog.close()
    })
  }

  profileDialog.addEventListener("close", () => {
    profileButton.setAttribute("aria-expanded", "false")
    confirmingRemove = false
    setProfileError(null)
    const trigger = profileTrigger
    profileTrigger = null
    restoreFocus(trigger)
  })

  profileDialog.addEventListener("cancel", () => {
    // native dialog closes on Escape; the close listener restores focus
  })

  profileDialog.addEventListener("click", (event) => {
    if (!(event.target instanceof Element)) return
    const actionEl = event.target.closest<HTMLElement>("[data-dialog-action]")
    if (!actionEl) return
    const action = actionEl.dataset.dialogAction
    if (action === "connect-key" || action === "replace-key") {
      profileTrigger = null
      profileDialog.close()
      openKey(action === "replace-key" ? "replace" : "connect", profileButton)
    } else if (action === "ask-remove-key") {
      confirmingRemove = true
      setProfileError(null)
      renderProfile(lastState)
    } else if (action === "cancel-remove-key") {
      confirmingRemove = false
      renderProfile(lastState)
    } else if (action === "confirm-remove-key") {
      void removeKey()
    }
  })

  keyDialog.addEventListener("close", () => {
    keyInput.value = ""
    setKeyError(null)
    if (!keySaved) handlers.onKeyDialogClosed()
    keySaved = false
    const trigger = keyTrigger
    keyTrigger = null
    restoreFocus(trigger)
  })

  keyForm.addEventListener("submit", (event) => {
    event.preventDefault()
    void submitKey()
  })

  vaultDialog.addEventListener("close", () => {
    const trigger = vaultTrigger
    vaultTrigger = null
    restoreFocus(trigger)
  })

  vaultDialog.addEventListener("click", (event) => {
    if (!(event.target instanceof Element)) return
    const actionEl = event.target.closest<HTMLElement>("[data-dialog-action]")
    if (actionEl?.dataset.dialogAction === "retry-vault") void handlers.loadVault()
  })

  for (const [value, input] of themeInputs) {
    input.addEventListener("change", () => {
      if (input.checked) handlers.onThemeChange(value)
    })
  }

  byId<HTMLButtonElement>("open-vault").addEventListener("click", () => openVault(byId<HTMLElement>("open-vault")))
  logoutButton.addEventListener("click", () => {
    void doLogout()
  })

  return {
    sync(state: AppState): void {
      lastState = state
      renderProfile(state)
      renderVault(state)
    },
    openProfile,
    openKey,
    openVault,
  }
}
