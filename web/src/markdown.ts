import { safeHttpUrl } from "./format"

export interface CitationSource {
  id?: string | number
  url?: string
  title?: string
  domain?: string
}

export type SourceInput = string | CitationSource

export type InlineNode =
  | { type: "text"; text: string }
  | { type: "strong"; children: InlineNode[] }
  | { type: "em"; children: InlineNode[] }
  | { type: "code"; text: string }
  | { type: "link"; href: string; children: InlineNode[]; citation?: boolean }

export type BlockNode =
  | { type: "paragraph"; children: InlineNode[] }
  | { type: "heading"; level: 1 | 2 | 3; children: InlineNode[] }
  | { type: "list"; ordered: boolean; items: InlineNode[][] }
  | { type: "code"; text: string }

const LINK_PATTERN = /^\[([^\]\n]{1,200})\]\(([^()\s]{1,500})\)/
const CITATION_PATTERN = /^\[([A-Za-z0-9_-]{1,12})\]/

function isWordChar(char: string | undefined): boolean {
  return !!char && /[A-Za-z0-9À-ÿ]/.test(char)
}

function sourceUrl(source: SourceInput | undefined): string | null {
  if (typeof source === "string") return safeHttpUrl(source)
  if (!source || typeof source !== "object") return null
  return safeHttpUrl(source.url)
}

function resolveCitation(sources: SourceInput[], marker: string): string | null {
  if (sources.length === 0) return null
  for (const source of sources) {
    if (typeof source === "object" && source !== null && source.id !== undefined && String(source.id) === marker) {
      return sourceUrl(source)
    }
  }
  if (/^\d{1,2}$/.test(marker)) {
    const index = Number(marker)
    if (index >= 1 && index <= sources.length) return sourceUrl(sources[index - 1])
  }
  return null
}

export function parseInline(input: string, sources: SourceInput[] = []): InlineNode[] {
  const nodes: InlineNode[] = []
  let buffer = ""
  const flush = () => {
    if (buffer) {
      nodes.push({ type: "text", text: buffer })
      buffer = ""
    }
  }
  let i = 0
  while (i < input.length) {
    const char = input[i]
    if (char === "`") {
      const end = input.indexOf("`", i + 1)
      if (end > i + 1) {
        flush()
        nodes.push({ type: "code", text: input.slice(i + 1, end) })
        i = end + 1
        continue
      }
      buffer += char
      i += 1
      continue
    }
    if (char === "*" && input[i + 1] === "*") {
      const end = input.indexOf("**", i + 2)
      if (end > i + 2) {
        flush()
        nodes.push({ type: "strong", children: parseInline(input.slice(i + 2, end), sources) })
        i = end + 2
        continue
      }
      buffer += char
      i += 1
      continue
    }
    if (char === "_" && !isWordChar(input[i - 1]) && input[i + 1] !== "_") {
      const end = input.indexOf("_", i + 1)
      if (end > i + 1 && !isWordChar(input[end - 1])) {
        flush()
        nodes.push({ type: "em", children: parseInline(input.slice(i + 1, end), sources) })
        i = end + 1
        continue
      }
      buffer += char
      i += 1
      continue
    }
    if (char === "[") {
      const rest = input.slice(i)
      const linkMatch = LINK_PATTERN.exec(rest)
      if (linkMatch) {
        const label = linkMatch[1] ?? ""
        const href = safeHttpUrl(linkMatch[2] ?? "")
        if (href) {
          flush()
          nodes.push({ type: "link", href, children: parseInline(label, sources) })
        } else {
          buffer += linkMatch[0]
        }
        i += linkMatch[0].length
        continue
      }
      const citeMatch = CITATION_PATTERN.exec(rest)
      if (citeMatch) {
        const marker = citeMatch[1] ?? ""
        const href = resolveCitation(sources, marker)
        if (href) {
          flush()
          nodes.push({ type: "link", href, citation: true, children: [{ type: "text", text: citeMatch[0] }] })
        } else {
          buffer += citeMatch[0]
        }
        i += citeMatch[0].length
        continue
      }
      buffer += char
      i += 1
      continue
    }
    buffer += char
    i += 1
  }
  flush()
  return nodes
}

export function parseMarkdown(input: string, sources: SourceInput[] = []): BlockNode[] {
  const lines = input.replace(/\r\n?/g, "\n").split("\n")
  const blocks: BlockNode[] = []
  let paragraph: string[] = []

  const flushParagraph = () => {
    if (paragraph.length > 0) {
      blocks.push({ type: "paragraph", children: parseInline(paragraph.join(" ").trim(), sources) })
      paragraph = []
    }
  }

  let i = 0
  while (i < lines.length) {
    const line = lines[i] ?? ""
    const trimmed = line.trim()
    if (!trimmed) {
      flushParagraph()
      i += 1
      continue
    }
    if (trimmed.startsWith("```")) {
      flushParagraph()
      const codeLines: string[] = []
      i += 1
      while (i < lines.length && !(lines[i] ?? "").trim().startsWith("```")) {
        codeLines.push(lines[i] ?? "")
        i += 1
      }
      if (i < lines.length) i += 1
      blocks.push({ type: "code", text: codeLines.join("\n") })
      continue
    }
    const heading = /^(#{1,3})\s+(.+)$/.exec(trimmed)
    if (heading) {
      flushParagraph()
      const level = Math.min(3, Math.max(1, (heading[1] ?? "#").length)) as 1 | 2 | 3
      blocks.push({ type: "heading", level, children: parseInline((heading[2] ?? "").trim(), sources) })
      i += 1
      continue
    }
    const listMatch = /^\s*(?:([-*])|(\d+)\.)\s+(.+)$/.exec(line)
    if (listMatch) {
      flushParagraph()
      const ordered = !!listMatch[2]
      const items: InlineNode[][] = []
      while (i < lines.length) {
        const current = lines[i] ?? ""
        const itemMatch = /^\s*(?:([-*])|(\d+)\.)\s+(.+)$/.exec(current)
        if (!itemMatch || !!itemMatch[2] !== ordered) break
        items.push(parseInline((itemMatch[3] ?? "").trim(), sources))
        i += 1
      }
      blocks.push({ type: "list", ordered, items })
      continue
    }
    if (trimmed.startsWith(">")) {
      flushParagraph()
      blocks.push({ type: "paragraph", children: parseInline(trimmed.replace(/^>\s?/, ""), sources) })
      i += 1
      continue
    }
    paragraph.push(trimmed)
    i += 1
  }
  flushParagraph()
  return blocks
}

function appendInline(doc: Document, parent: Node, nodes: InlineNode[]): void {
  for (const node of nodes) {
    if (node.type === "text") {
      parent.appendChild(doc.createTextNode(node.text))
    } else if (node.type === "code") {
      const code = doc.createElement("code")
      code.textContent = node.text
      parent.appendChild(code)
    } else if (node.type === "strong") {
      const strong = doc.createElement("strong")
      appendInline(doc, strong, node.children)
      parent.appendChild(strong)
    } else if (node.type === "em") {
      const em = doc.createElement("em")
      appendInline(doc, em, node.children)
      parent.appendChild(em)
    } else {
      const link = doc.createElement("a")
      link.setAttribute("href", node.href)
      link.setAttribute("target", "_blank")
      link.setAttribute("rel", "noopener noreferrer")
      if (node.citation) link.setAttribute("class", "cite")
      appendInline(doc, link, node.children)
      parent.appendChild(link)
    }
  }
}

export function renderMarkdown(doc: Document, input: string, options: { sources?: SourceInput[] } = {}): DocumentFragment {
  const fragment = doc.createDocumentFragment()
  for (const block of parseMarkdown(input, options.sources ?? [])) {
    if (block.type === "paragraph") {
      const paragraph = doc.createElement("p")
      appendInline(doc, paragraph, block.children)
      fragment.appendChild(paragraph)
    } else if (block.type === "heading") {
      const heading = block.level === 1 ? doc.createElement("h2") : block.level === 2 ? doc.createElement("h3") : doc.createElement("h4")
      appendInline(doc, heading, block.children)
      fragment.appendChild(heading)
    } else if (block.type === "list") {
      const list = block.ordered ? doc.createElement("ol") : doc.createElement("ul")
      for (const item of block.items) {
        const li = doc.createElement("li")
        appendInline(doc, li, item)
        list.appendChild(li)
      }
      fragment.appendChild(list)
    } else {
      const pre = doc.createElement("pre")
      const code = doc.createElement("code")
      code.textContent = block.text
      pre.appendChild(code)
      fragment.appendChild(pre)
    }
  }
  return fragment
}
