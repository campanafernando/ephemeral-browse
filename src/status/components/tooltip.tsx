// Rowser tooltip: focus/click/hover popover plus an always-associated aria-describedby role="tooltip" node.
import { createSignal, createUniqueId, Show, type JSX } from "solid-js"

export interface TooltipProps {
  value: JSX.Element
  label?: string
  placement?: "top" | "bottom" | "left" | "right"
  children?: JSX.Element
}

export function Tooltip(props: TooltipProps) {
  const id = `rs-tooltip-${createUniqueId()}`
  const [open, setOpen] = createSignal(false)
  const close = () => setOpen(false)
  return (
    <span class="rs-tooltip" data-placement={props.placement ?? "top"}>
      <button
        type="button"
        class="rs-tooltip-trigger"
        aria-label={props.label}
        aria-describedby={id}
        aria-expanded={open()}
        onPointerEnter={(event) => {
          if (event.pointerType !== "touch") setOpen(true)
        }}
        onPointerLeave={(event) => {
          if (event.pointerType !== "touch" && !event.currentTarget.matches(":focus-visible")) close()
        }}
        onFocusIn={() => setOpen(true)}
        onFocusOut={close}
        onClick={() => setOpen((value) => !value)}
        onKeyDown={(event) => {
          if (event.key === "Escape") {
            event.stopPropagation()
            close()
          }
        }}
      >
        <Show when={props.children} fallback={<span aria-hidden="true">i</span>}>
          {props.children}
        </Show>
      </button>
      <span id={id} role="tooltip" class="rs-tooltip-content" data-open={open() ? "" : undefined}>
        {props.value}
      </span>
    </span>
  )
}
