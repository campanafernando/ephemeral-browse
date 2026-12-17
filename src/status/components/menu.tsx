// Rowser menu: Kobalte's accessible dropdown menu with the small surface the install-method picker needs.
import { DropdownMenu } from "@kobalte/core/dropdown-menu"
import { type ComponentProps, Show, splitProps, type JSX, type ParentProps } from "solid-js"
import { Icon } from "./icons"

function MenuRoot(props: ComponentProps<typeof DropdownMenu>) {
  return <DropdownMenu {...props} />
}

function MenuTrigger(props: ComponentProps<typeof DropdownMenu.Trigger>) {
  return <DropdownMenu.Trigger {...props} />
}

function MenuPortal(props: ComponentProps<typeof DropdownMenu.Portal>) {
  return <DropdownMenu.Portal {...props} />
}

function MenuContent(props: ComponentProps<typeof DropdownMenu.Content>) {
  const [local, rest] = splitProps(props, ["class", "children"])
  return (
    <DropdownMenu.Content {...rest} class={`rs-menu-content${local.class ? ` ${local.class}` : ""}`}>
      {local.children}
    </DropdownMenu.Content>
  )
}

interface MenuRadioItemProps {
  value: string
  closeOnSelect?: boolean
  disabled?: boolean
  class?: string
  shortcut?: JSX.Element | string
  children?: JSX.Element
}

function MenuRadioItem(props: ParentProps<MenuRadioItemProps>) {
  const [local, rest] = splitProps(props, ["class", "children", "shortcut"])
  return (
    <DropdownMenu.RadioItem
      value={rest.value}
      closeOnSelect={rest.closeOnSelect}
      disabled={rest.disabled}
      class={`rs-menu-item${local.class ? ` ${local.class}` : ""}`}
    >
      <span class="rs-menu-item-content">{local.children}</span>
      <Show when={local.shortcut}>{(shortcut) => <span class="rs-menu-item-shortcut">{shortcut()}</span>}</Show>
      <DropdownMenu.ItemIndicator class="rs-menu-item-indicator">
        <Icon name="check" size="small" />
      </DropdownMenu.ItemIndicator>
    </DropdownMenu.RadioItem>
  )
}

export const Menu = Object.assign(MenuRoot, {
  Trigger: MenuTrigger,
  Portal: MenuPortal,
  Content: MenuContent,
  RadioGroup: DropdownMenu.RadioGroup,
  RadioItem: MenuRadioItem,
})
