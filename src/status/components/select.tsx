// Rowser select: a native <select> with Rowser chrome, keeping platform keyboard and screen-reader behavior.
import { For } from "solid-js"
import { Icon } from "./icons"

export interface SelectProps<T> {
  options: T[]
  current?: T
  value?: (option: T) => string
  label?: (option: T) => string
  placement?: string
  gutter?: number
  onSelect?: (option: T | null) => void
  disabled?: boolean
  class?: string
  "aria-label"?: string
  "aria-labelledby"?: string
}

export function Select<T>(props: SelectProps<T>) {
  const valueOf = (option: T) => (props.value ? props.value(option) : String(option))
  const labelOf = (option: T) => (props.label ? props.label(option) : String(option))
  return (
    <span class={`rs-select-wrap${props.class ? ` ${props.class}` : ""}`} data-placement={props.placement}>
      <select
        class="rs-select"
        value={props.current === undefined ? "" : valueOf(props.current)}
        disabled={props.disabled}
        aria-label={props["aria-label"]}
        aria-labelledby={props["aria-labelledby"]}
        onChange={(event) => {
          const next = props.options.find((option) => valueOf(option) === event.currentTarget.value)
          props.onSelect?.(next ?? null)
        }}
      >
        <For each={props.options}>{(option) => <option value={valueOf(option)}>{labelOf(option)}</option>}</For>
      </select>
      <span class="rs-select-chevron" aria-hidden="true">
        <Icon name="outline-chevron-down" size="small" />
      </span>
    </span>
  )
}
