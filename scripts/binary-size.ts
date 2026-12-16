// Measures a release binary and compares it with the baseline of the same target only (V1-BACKLOG B5).
//   bun scripts/binary-size.ts --target linux-x64 --binary <path> [--strict] [--summary <file>]
//   bun scripts/binary-size.ts --target linux-x64 --binary <path> --update
// A target without a baseline entry is only recorded: a host build, a zigbuild and another platform are different
// targets and are never compared with each other. --strict exits 1 on a same-target regression over --threshold
// (default 10%). --update writes only this target into scripts/binary-size-baseline.json.
import { appendFile, readFile, stat, writeFile } from "node:fs/promises"
import path from "node:path"
import { parseArgs } from "node:util"

export const DEFAULT_THRESHOLD = 0.1

export type SizeBaseline = {
  note?: string
  targets: Record<string, { bytes: number }>
}

export type SizeResult = {
  target: string
  bytes: number
  baseline?: number
  ratio?: number
  status: "new" | "ok" | "regression"
  message: string
}

const mib = (bytes: number) => `${(bytes / 1024 / 1024).toFixed(2)} MiB`

/** Compares `bytes` with `baseline.targets[target]` only; another target's entry is never used. */
export function compareSize(target: string, bytes: number, baseline: SizeBaseline, threshold = DEFAULT_THRESHOLD): SizeResult {
  const known = baseline.targets[target]?.bytes
  if (known === undefined)
    return {
      target,
      bytes,
      status: "new",
      message: `${target}: ${mib(bytes)} (${bytes} B), no baseline for this target yet (recorded only; other targets are never compared)`,
    }
  const ratio = bytes / known - 1
  const percent = `${ratio >= 0 ? "+" : ""}${(ratio * 100).toFixed(1)}%`
  if (bytes > known * (1 + threshold))
    return {
      target,
      bytes,
      baseline: known,
      ratio,
      status: "regression",
      message: `${target}: ${mib(bytes)} (${bytes} B) vs baseline ${mib(known)} (${known} B): ${percent}, over the ${(threshold * 100).toFixed(0)}% budget`,
    }
  return {
    target,
    bytes,
    baseline: known,
    ratio,
    status: "ok",
    message: `${target}: ${mib(bytes)} (${bytes} B) vs baseline ${mib(known)} (${known} B): ${percent}`,
  }
}

/** Parses and validates a baseline file's JSON. */
export function parseBaseline(text: string): SizeBaseline {
  const data = JSON.parse(text) as Partial<SizeBaseline>
  const targets = data.targets ?? {}
  for (const [name, entry] of Object.entries(targets))
    if (!/^[a-z0-9]+(-[a-z0-9]+)*$/.test(name) || !Number.isSafeInteger(entry?.bytes) || entry.bytes <= 0)
      throw new Error(`invalid baseline entry ${JSON.stringify(name)}: ${JSON.stringify(entry)}`)
  return { ...(data.note ? { note: data.note } : {}), targets }
}

if (import.meta.main) {
  const { values } = parseArgs({
    options: {
      target: { type: "string" },
      binary: { type: "string" },
      baseline: { type: "string" },
      threshold: { type: "string" },
      strict: { type: "boolean" },
      update: { type: "boolean" },
      summary: { type: "string" },
    },
  })
  const fail = (message: string): never => {
    console.error(`✗ ${message}`)
    process.exit(1)
  }
  const usage = "usage: bun scripts/binary-size.ts --target <target> --binary <file> [--baseline <file>] [--threshold 0.1] [--strict] [--update] [--summary <file>]"
  const target = values.target ?? fail(usage)
  const binary = values.binary ?? fail(usage)
  if (!/^[a-z0-9]+(-[a-z0-9]+)*$/.test(target)) fail(`target ${JSON.stringify(target)} is not a slug like linux-x64`)
  const threshold = values.threshold === undefined ? DEFAULT_THRESHOLD : Number(values.threshold)
  if (!Number.isFinite(threshold) || threshold < 0) fail(`threshold ${values.threshold} is not a non-negative number`)
  const baselineFile = path.resolve(values.baseline ?? path.join(import.meta.dir, "binary-size-baseline.json"))
  const baselineText = await readFile(baselineFile, "utf8").catch(() => fail(`can't read baseline ${baselineFile}`))
  const baseline = parseBaseline(baselineText)
  const info = await stat(binary).catch(() => undefined)
  const bytes = info?.isFile() ? info.size : 0
  if (!bytes) fail(`${binary} is not a file`)
  const result = compareSize(target, bytes, baseline, threshold)
  console.log(result.message)
  if (values.update) {
    baseline.targets[target] = { bytes }
    await writeFile(baselineFile, JSON.stringify(baseline, null, 2) + "\n")
    console.log(`✓ updated ${path.relative(process.cwd(), baselineFile)}: ${target} = ${bytes} B`)
  }
  if (values.summary) await appendFile(values.summary, `### Binary size (${target})\n\n- ${result.message}\n`)
  if (result.status === "regression" && values.strict && !values.update) process.exit(1)
}
