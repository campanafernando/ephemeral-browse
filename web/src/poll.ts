export interface TimerApi {
  setTimeout: (fn: () => void, ms: number) => unknown
  clearTimeout: (handle: unknown) => void
  now: () => number
}

const defaultTimers: TimerApi = {
  setTimeout: (fn, ms) => globalThis.setTimeout(fn, ms),
  clearTimeout: (handle) => globalThis.clearTimeout(handle as ReturnType<typeof globalThis.setTimeout>),
  now: () => Date.now(),
}

export const DEFAULT_BACKOFF_MS = [2000, 4000, 8000, 15000] as const

export function shouldAcceptSeq(renderedSeq: number, incomingSeq: number): boolean {
  return Number.isFinite(incomingSeq) && incomingSeq > renderedSeq
}

export interface PollerOptions {
  intervalMs: number | (() => number)
  backoffMs?: readonly number[]
  isVisible?: () => boolean
  isOnline?: () => boolean
  timers?: TimerApi
  immediate?: boolean
  run: (signal: AbortSignal) => Promise<boolean | void> | boolean | void
  onError?: (error: unknown, attempt: number) => void
}

export class Poller {
  private readonly timers: TimerApi
  private timer: unknown = null
  private controller: AbortController | null = null
  private running = false
  private failures = 0
  private tickId = 0

  constructor(private readonly opts: PollerOptions) {
    this.timers = opts.timers ?? defaultTimers
  }

  get active(): boolean {
    return this.running
  }

  start(immediate = this.opts.immediate ?? true): void {
    if (this.running) return
    this.running = true
    this.failures = 0
    this.clearTimer()
    if (immediate) void this.tick()
    else this.schedule(this.interval())
  }

  stop(): void {
    this.running = false
    this.tickId += 1
    this.clearTimer()
    this.controller?.abort()
    this.controller = null
  }

  refresh(): void {
    if (!this.running) return
    if (!this.canRun()) {
      this.clearTimer()
      return
    }
    if (this.timer !== null || this.controller) return
    void this.tick()
  }

  triggerNow(): void {
    if (!this.running || !this.canRun()) return
    this.clearTimer()
    this.controller?.abort()
    this.controller = null
    void this.tick()
  }

  resetBackoff(): void {
    this.failures = 0
  }

  private interval(): number {
    return typeof this.opts.intervalMs === "function" ? this.opts.intervalMs() : this.opts.intervalMs
  }

  private canRun(): boolean {
    return (this.opts.isVisible?.() ?? true) && (this.opts.isOnline?.() ?? true)
  }

  private clearTimer(): void {
    if (this.timer !== null) {
      this.timers.clearTimeout(this.timer)
      this.timer = null
    }
  }

  private schedule(delay: number): void {
    if (!this.running) return
    this.clearTimer()
    if (!this.canRun()) return
    this.timer = this.timers.setTimeout(() => {
      this.timer = null
      void this.tick()
    }, Math.max(0, delay))
  }

  private async tick(): Promise<void> {
    if (!this.running || !this.canRun()) return
    const id = ++this.tickId
    const controller = new AbortController()
    this.controller = controller
    try {
      const result = await this.opts.run(controller.signal)
      if (!this.running || id !== this.tickId) return
      if (controller.signal.aborted) return
      this.controller = null
      if (result === false) {
        this.running = false
        this.clearTimer()
        return
      }
      this.failures = 0
      this.schedule(this.interval())
    } catch (error) {
      if (!this.running || id !== this.tickId) return
      this.controller = null
      if (controller.signal.aborted) return
      this.failures += 1
      const backoff = this.opts.backoffMs?.length ? this.opts.backoffMs : DEFAULT_BACKOFF_MS
      const delay = backoff[Math.min(this.failures - 1, backoff.length - 1)] ?? 15000
      try {
        this.opts.onError?.(error, this.failures)
      } catch {
        // onError must never break the polling loop
      }
      this.schedule(delay)
    }
  }
}
