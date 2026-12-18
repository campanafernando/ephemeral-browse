export function relativeTime(iso: string | null | undefined, now: number = Date.now(), locale = "pt-BR"): string {
  if (!iso) return "—"
  const t = Date.parse(iso)
  if (!Number.isFinite(t)) return "—"
  const diff = now - t
  if (Math.abs(diff) < 45_000) return "agora"
  const rtf = new Intl.RelativeTimeFormat(locale, { numeric: "always" })
  const minutes = Math.round(diff / 60_000)
  if (Math.abs(minutes) < 60) return rtf.format(-minutes, "minute")
  const hours = Math.round(diff / 3_600_000)
  if (Math.abs(hours) < 24) return rtf.format(-hours, "hour")
  const days = Math.round(diff / 86_400_000)
  if (Math.abs(days) < 7) return rtf.format(-days, "day")
  return new Intl.DateTimeFormat(locale, { day: "2-digit", month: "2-digit" }).format(new Date(t))
}

export function formatDateTime(iso: string | null | undefined, locale = "pt-BR"): string {
  if (!iso) return "—"
  const t = Date.parse(iso)
  if (!Number.isFinite(t)) return "—"
  return new Intl.DateTimeFormat(locale, {
    day: "2-digit",
    month: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
  }).format(new Date(t))
}

export function safeHttpUrl(value: string | null | undefined): string | null {
  if (typeof value !== "string") return null
  const trimmed = value.trim()
  if (!trimmed || /[\u0000-\u001f\u007f\s]/.test(trimmed)) return null
  try {
    const url = new URL(trimmed)
    if (url.protocol !== "http:" && url.protocol !== "https:") return null
    if (url.username || url.password) return null
    return url.href
  } catch {
    return null
  }
}

export function domainOf(value: string | null | undefined): string {
  const safe = safeHttpUrl(value)
  if (!safe) return ""
  try {
    return new URL(safe).hostname
  } catch {
    return ""
  }
}

export function originOf(value: string | null | undefined): string {
  const safe = safeHttpUrl(value)
  if (!safe) return ""
  try {
    const url = new URL(safe)
    return `${url.protocol}//${url.host}`
  } catch {
    return ""
  }
}

export function truncate(value: string, max: number): string {
  if (max <= 0) return ""
  const chars = Array.from(value)
  if (chars.length <= max) return value
  if (max === 1) return "…"
  return chars.slice(0, max - 1).join("") + "…"
}

export function pluralize(count: number, one: string, many: string): string {
  return `${count} ${count === 1 ? one : many}`
}
