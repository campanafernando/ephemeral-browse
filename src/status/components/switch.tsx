// Rowser switch: Kobalte's accessible switch primitive with Rowser markup.
import { Control, Description, ErrorMessage, Input, Label, Root, Thumb } from "@kobalte/core/switch"
import { Show, splitProps, type ParentProps } from "solid-js"
import type { ComponentProps } from "solid-js"

export interface SwitchProps extends ParentProps<ComponentProps<typeof Root>> {
  hideLabel?: boolean
  description?: string
  class?: string
}

export function Switch(props: SwitchProps) {
  const [local, others] = splitProps(props, ["children", "class", "hideLabel", "description"])
  return (
    <Root {...others} class={`rs-switch${local.class ? ` ${local.class}` : ""}`} data-component="rs-switch">
      <Input data-slot="rs-switch-input" class="rs-switch-input" />
      <Show when={local.children}>
        {(label) => (
          <Label data-slot="rs-switch-label" classList={{ "rs-switch-label": true, "sr-only": !!local.hideLabel }}>
            {label()}
          </Label>
        )}
      </Show>
      <Show when={local.description}>
        <Description data-slot="rs-switch-description">{local.description}</Description>
      </Show>
      <Control data-slot="rs-switch-control" class="rs-switch-control">
        <Thumb data-slot="rs-switch-thumb" class="rs-switch-thumb" />
      </Control>
      <ErrorMessage data-slot="rs-switch-error" />
    </Root>
  )
}
