export function el<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  attrs?: Record<string, string | boolean | null | undefined>,
  children?: (Node | string | null | undefined)[],
): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag)
  if (attrs) {
    for (const [name, value] of Object.entries(attrs)) {
      if (value === false || value === null || value === undefined) continue
      if (value === true) node.setAttribute(name, "")
      else node.setAttribute(name, value)
    }
  }
  if (children) {
    for (const child of children) {
      if (child === null || child === undefined) continue
      node.append(typeof child === "string" ? document.createTextNode(child) : child)
    }
  }
  return node
}

export function textNode(value: string): Text {
  return document.createTextNode(value)
}

export function clear(node: Element | DocumentFragment): void {
  while (node.firstChild) node.removeChild(node.firstChild)
}

export function setText(node: Element, value: string): void {
  if (node.textContent !== value) node.textContent = value
}

export function setHidden(node: HTMLElement, hidden: boolean): void {
  if (node.hidden !== hidden) node.hidden = hidden
}

export function setAttr(node: Element, name: string, value: string | null): void {
  const current = node.getAttribute(name)
  if (value === null) {
    if (current !== null) node.removeAttribute(name)
  } else if (current !== value) {
    node.setAttribute(name, value)
  }
}

export function byId<T extends HTMLElement = HTMLElement>(id: string): T {
  const node = document.getElementById(id)
  if (!node) throw new Error(`missing element: ${id}`)
  return node as T
}
