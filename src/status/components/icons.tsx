// Rowser status icon set: a small inline SVG catalog, no sprite or external asset.
import { type ComponentProps, splitProps, type JSX } from "solid-js"

export type IconName =
  | "refresh"
  | "copy"
  | "check"
  | "info"
  | "outline-chevron-down"
  | "outline-chevron-right"
  | "close"

interface IconDef {
  viewBox: string
  body: () => JSX.Element
}

const icons: Record<IconName, IconDef> = {
  refresh: {
    viewBox: "0 0 20 20",
    body: () => (
      <path
        d="M16.25 7.5A6.5 6.5 0 1 0 16.5 11M16.25 3.5v4h-4"
        stroke="currentColor"
        stroke-linecap="round"
        stroke-linejoin="round"
      />
    ),
  },
  copy: {
    viewBox: "0 0 16 16",
    body: () => (
      <>
        <path d="M9.5 3.5V1.5H1.5V10.5H4.5" stroke-linecap="round" stroke-linejoin="round" stroke="currentColor" />
        <path d="M6.5 14.5V5.5H14.5V14.5H6.5Z" stroke-linecap="round" stroke-linejoin="round" stroke="currentColor" />
      </>
    ),
  },
  check: {
    viewBox: "0 0 16 16",
    body: () => (
      <path
        d="M4.5 7.5L7 11.5L11.5 4.5"
        stroke-linecap="round"
        stroke-linejoin="round"
        stroke="currentColor"
      />
    ),
  },
  info: {
    viewBox: "0 0 16 16",
    body: () => (
      <g transform="translate(2 2)">
        <path
          d="M12 12H0V0H12V12ZM1 1V11H11V1H1ZM6.5791 4.81641V9.37207H5.5791V5.81641H4.46777V4.81641H6.5791ZM6.85645 2.62891V3.62891H5.30078V2.62891H6.85645Z"
          fill="currentColor"
        />
      </g>
    ),
  },
  "outline-chevron-down": {
    viewBox: "0 0 16 16",
    body: () => (
      <g transform="rotate(180 8 8)">
        <path
          d="M4.5 9.5L8 6.5L11.5 9.5"
          stroke-linecap="round"
          stroke-linejoin="round"
          stroke="currentColor"
        />
      </g>
    ),
  },
  "outline-chevron-right": {
    viewBox: "0 0 16 16",
    body: () => (
      <g transform="rotate(90 8 8)">
        <path
          d="M4.5 9.5L8 6.5L11.5 9.5"
          stroke-linecap="round"
          stroke-linejoin="round"
          stroke="currentColor"
        />
      </g>
    ),
  },
  close: {
    viewBox: "0 0 16 16",
    body: () => (
      <path
        d="M4.5 11.5L8 8M8 8L11.5 4.5M8 8L4.5 4.5M8 8L11.5 11.5"
        stroke-linecap="round"
        stroke="currentColor"
      />
    ),
  },
}

export interface IconProps extends Omit<ComponentProps<"svg">, "name"> {
  name: IconName
  size?: "small" | "normal" | "large"
}

export function Icon(props: IconProps) {
  const [local, rest] = splitProps(props, ["name", "size", "class"])
  const def = () => icons[local.name]
  const px = () => (local.size === "large" ? 20 : local.size === "small" ? 14 : 16)
  return (
    <svg
      {...rest}
      class={`rs-icon${local.class ? ` ${local.class}` : ""}`}
      width={px()}
      height={px()}
      viewBox={def().viewBox}
      fill="none"
      xmlns="http://www.w3.org/2000/svg"
      aria-hidden={rest["aria-hidden"] ?? "true"}
    >
      {def().body()}
    </svg>
  )
}
