// Rowser toast: a small region plus showToast, announced through a polite live region.
import { createSignal, For, Show } from "solid-js"
import { Icon } from "./icons"

export interface ToastOptions {
  title: string
  description?: string
  variant?: "default" | "success" | "error"
  duration?: number
}

interface ToastItem extends ToastOptions {
  id: number
}

const [toasts, setToasts] = createSignal<ToastItem[]>([])
let nextId = 0

function dismissToast(id: number) {
  setToasts((list) => list.filter((toast) => toast.id !== id))
}

export function showToast(options: ToastOptions | string) {
  const item = typeof options === "string" ? { title: options } : options
  const id = ++nextId
  setToasts((list) => [...list, { ...item, id }])
  const duration = item.duration ?? 5000
  if (duration > 0) setTimeout(() => dismissToast(id), duration)
  return id
}

function ToastRegion() {
  return (
    <div class="rs-toast-region" role="status" aria-live="polite" aria-label="Notifications">
      <For each={toasts()}>
        {(toast) => (
          <div class={`rs-toast rs-toast--${toast.variant ?? "default"}`}>
            <div class="rs-toast-body">
              <div class="rs-toast-title">{toast.title}</div>
              <Show when={toast.description}>{(text) => <div class="rs-toast-description">{text()}</div>}</Show>
            </div>
            <button
              type="button"
              class="rs-toast-close"
              aria-label="Dismiss notification"
              onClick={() => dismissToast(toast.id)}
            >
              <Icon name="close" size="small" />
            </button>
          </div>
        )}
      </For>
    </div>
  )
}

export const Toast = { Region: ToastRegion }
