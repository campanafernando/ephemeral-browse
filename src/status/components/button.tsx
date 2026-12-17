// Rowser buttons: native buttons with the few variants the status pages use.
import { type ComponentProps, Show, splitProps, type JSX } from "solid-js"
import { Icon, type IconName } from "./icons"

export interface ButtonProps extends ComponentProps<"button"> {
  variant?: "neutral" | "contrast" | "ghost" | "ghost-muted"
  size?: "small" | "normal" | "large"
  icon?: IconName
}

export function Button(props: ButtonProps) {
  const [local, rest] = splitProps(props, ["variant", "size", "icon", "class", "children"])
  return (
    <button
      type="button"
      {...rest}
      class={`rs-button${local.class ? ` ${local.class}` : ""}`}
      data-variant={local.variant ?? "neutral"}
      data-size={local.size ?? "normal"}
      data-disabled={rest.disabled ? "" : undefined}
    >
      <Show when={local.icon}>{(name) => <Icon name={name()} size={local.size === "small" ? "small" : "normal"} />}</Show>
      {local.children}
    </button>
  )
}

export interface IconButtonProps extends ComponentProps<"button"> {
  variant?: "neutral" | "contrast" | "ghost" | "ghost-muted"
  size?: "small" | "normal" | "large"
  icon?: JSX.Element
}

export function IconButton(props: IconButtonProps) {
  const [local, rest] = splitProps(props, ["variant", "size", "icon", "class"])
  return (
    <button
      type="button"
      {...rest}
      class={`rs-icon-button${local.class ? ` ${local.class}` : ""}`}
      data-variant={local.variant ?? "neutral"}
      data-size={local.size ?? "normal"}
      data-disabled={rest.disabled ? "" : undefined}
    >
      {local.icon}
    </button>
  )
}
