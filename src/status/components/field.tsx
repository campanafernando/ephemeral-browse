// Rowser form primitives: Field/Field.Label and TextInput.
import { type ComponentProps, createContext, createUniqueId, splitProps, useContext, type ParentProps } from "solid-js"

interface FieldContextValue {
  controlId: string
  labelId: string
}

const FieldContext = createContext<FieldContextValue>()

function FieldRoot(props: ParentProps<ComponentProps<"div">>) {
  const [local, rest] = splitProps(props, ["class", "children"])
  const controlId = `rs-field-control-${createUniqueId()}`
  const labelId = `rs-field-label-${createUniqueId()}`
  return (
    <FieldContext.Provider value={{ controlId, labelId }}>
      <div {...rest} class={`rs-field${local.class ? ` ${local.class}` : ""}`}>
        {local.children}
      </div>
    </FieldContext.Provider>
  )
}

function FieldLabel(props: ParentProps<ComponentProps<"label">>) {
  const [local, rest] = splitProps(props, ["class", "children"])
  const field = useContext(FieldContext)
  return (
    <label
      {...rest}
      id={field?.labelId}
      for={field?.controlId}
      class={`rs-field-label${local.class ? ` ${local.class}` : ""}`}
    >
      {local.children}
    </label>
  )
}

export const Field = Object.assign(FieldRoot, { Label: FieldLabel })

export interface TextInputProps extends Omit<ComponentProps<"input">, "type"> {
  type?: string
  appearance?: "small" | "base" | "large"
  surface?: "base" | "layer-1" | "invisible"
}

export function TextInput(props: TextInputProps) {
  const field = useContext(FieldContext)
  const [local, rest] = splitProps(props, ["class", "appearance", "surface", "id", "aria-labelledby", "type"])
  const labelledBy = () => local["aria-labelledby"] ?? (rest["aria-label"] ? undefined : field?.labelId)
  return (
    <div
      class={`rs-text-input${local.class ? ` ${local.class}` : ""}`}
      data-appearance={local.appearance ?? "base"}
      data-surface={local.surface ?? "base"}
      data-disabled={rest.disabled ? "" : undefined}
    >
      <input
        {...rest}
        id={local.id ?? field?.controlId}
        type={local.type ?? "text"}
        aria-labelledby={labelledBy()}
      />
    </div>
  )
}
