// Pure calculations over what the browser recorded. Kept free of Playwright so
// they are unit-tested with vitest (metrics.test.ts).

/** A main-thread task longer than 50 ms (PerformanceLongTaskTiming). */
export interface LongTask {
  startTime: number
  duration: number
}

/** How long the main thread must stay free of long tasks to count as interactive. */
export const QUIET_WINDOW_MS = 5000

/**
 * Time to interactive, after Lighthouse's definition without the network
 * condition (the live feed keeps one request open for good): the end of the
 * last long task before the first window of `quietMs` without one, and never
 * before first contentful paint or DOMContentLoaded.
 *
 * Returns `undefined` when the recording (`observedUntil`) ends before such a
 * window, so the caller can record longer or fail.
 */
export function timeToInteractive(opts: {
  fcp: number
  domContentLoaded: number
  longTasks: LongTask[]
  observedUntil: number
  quietMs?: number
}): number | undefined {
  const quiet = opts.quietMs ?? QUIET_WINDOW_MS
  const tasks = [...opts.longTasks].sort((a, b) => a.startTime - b.startTime)
  let candidate = Math.max(opts.fcp, opts.domContentLoaded)
  for (const t of tasks) {
    const end = t.startTime + t.duration
    if (end <= candidate) continue
    if (t.startTime >= candidate + quiet) break
    candidate = end
  }
  return candidate + quiet <= opts.observedUntil ? candidate : undefined
}

/** Longest task in milliseconds, 0 when there were none. */
export const longestTask = (tasks: LongTask[]) =>
  tasks.reduce((m, t) => Math.max(m, t.duration), 0)

/** Longest gap between consecutive frame timestamps (requestAnimationFrame). */
export function maxFrameGap(timestamps: number[]): number {
  let worst = 0
  for (let i = 1; i < timestamps.length; i++) {
    worst = Math.max(worst, timestamps[i] - timestamps[i - 1])
  }
  return worst
}

/** One heap measurement: seconds since the start and bytes in use. */
export interface HeapSample {
  t: number
  bytes: number
}

/**
 * Heap growth over the run, from a least-squares line through the samples
 * (slope × duration), so one late garbage collection or allocation burst does
 * not decide the result. 0 with fewer than two samples.
 */
export function heapGrowth(samples: HeapSample[]): number {
  const n = samples.length
  if (n < 2) return 0
  const mt = samples.reduce((s, x) => s + x.t, 0) / n
  const mb = samples.reduce((s, x) => s + x.bytes, 0) / n
  let num = 0
  let den = 0
  for (const x of samples) {
    num += (x.t - mt) * (x.bytes - mb)
    den += (x.t - mt) ** 2
  }
  if (den === 0) return 0
  const span = samples[n - 1].t - samples[0].t
  return (num / den) * span
}

/** Bytes as a short human-readable string, for reports. */
export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KiB`
  return `${(bytes / 1024 / 1024).toFixed(2)} MiB`
}

/** One first load of a route, as `perf.e2e.ts` measures it. `tti` is missing
 * when the page never went quiet in the time allowed. */
export interface LoadSample {
  lcp: number
  tti: number | undefined
  longest: number
  total: number
}

/** The LCP one load recorded, or an error naming `where` when it recorded
 * none (#571). `recordTimings` leaves out the status bar's entries, but the
 * browser emits an entry only for a paint larger than every one before it,
 * the status bar's included: on a page whose largest paint is the status bar
 * no other entry comes, and an LCP of 0 would pass any budget. */
export function paintedLcp(lcp: number, where: string): number {
  if (!(lcp > 0)) throw new Error(`${where}: no largest contentful paint outside the status bar was recorded`)
  return lcp
}

/** Loads per route; the timing budgets apply to their median (#253), so one
 * slow runner sample doesn't fail a PR. */
export const LOAD_SAMPLES = 3

/** Middle value (the mean of the two middle ones for an even count); NaN for
 * none. */
export function median(values: readonly number[]): number {
  if (values.length === 0) return Number.NaN
  const s = [...values].sort((a, b) => a - b)
  const mid = s.length >> 1
  return s.length % 2 ? s[mid] : (s[mid - 1] + s[mid]) / 2
}

/** The loads as one sample: median LCP, interactive time and longest task,
 * and the most bytes any load took (bytes are checked on every load). A load
 * that never became interactive counts as infinitely slow, so the median has
 * no interactive time unless most loads had one. */
export function medianLoad(samples: readonly LoadSample[]): LoadSample {
  const tti = median(samples.map((s) => s.tti ?? Infinity))
  return {
    lcp: median(samples.map((s) => s.lcp)),
    tti: Number.isFinite(tti) ? tti : undefined,
    longest: median(samples.map((s) => s.longest)),
    total: Math.max(...samples.map((s) => s.total)),
  }
}

/** The time budgets one load is held to. */
export interface TimeBudgets {
  lcpMs: number
  interactiveMs: number
  longTaskMs: number
}

/** The load time budgets for this run: the device budgets, or on a CI runner
 * those plus `allowance` (a share, 0.1 for 10 %), rounded up to whole ms
 * (decision 142, #908). */
export function timeBudgets(load: TimeBudgets, onCi: boolean, allowance: number): TimeBudgets {
  // Rounded to a µs first, so 3500 × 1.1 is 3850, not 3851.
  const up = (ms: number) => (onCi ? Math.ceil(Math.round(ms * (1 + allowance) * 1000) / 1000) : ms)
  return { lcpMs: up(load.lcpMs), interactiveMs: up(load.interactiveMs), longTaskMs: up(load.longTaskMs) }
}

/** Which time budgets `m` misses: `lcp`, `interactive` (also when it never
 * became interactive) and `longest`. `checks` leaves out the ones a test
 * doesn't measure. */
export function timeMisses(
  m: LoadSample,
  b: TimeBudgets,
  checks: readonly ('lcp' | 'interactive' | 'longest')[] = ['lcp', 'interactive', 'longest'],
): string[] {
  const missed = {
    lcp: m.lcp > b.lcpMs,
    interactive: m.tti === undefined || m.tti > b.interactiveMs,
    longest: m.longest > b.longTaskMs,
  }
  return checks.filter((c) => missed[c])
}

/** The loads a budget is checked on (#908): `LOAD_SAMPLES` of them, and when
 * their median misses a time budget, as many again, the budget then checked
 * on the median of all of them. A real regression misses both times; one slow
 * stretch of a shared runner doesn't fail the PR. `first` is the first
 * median, reported next to the final one. */
export async function sampleWithRetry(
  sample: (n: number) => Promise<LoadSample>,
  misses: (m: LoadSample) => readonly string[],
): Promise<{ first: LoadSample; final: LoadSample; retried: boolean; samples: LoadSample[] }> {
  const samples: LoadSample[] = []
  for (let n = 1; n <= LOAD_SAMPLES; n++) samples.push(await sample(n))
  const first = medianLoad(samples)
  if (misses(first).length === 0) return { first, final: first, retried: false, samples }
  for (let n = LOAD_SAMPLES + 1; n <= 2 * LOAD_SAMPLES; n++) samples.push(await sample(n))
  return { first, final: medianLoad(samples), retried: true, samples }
}

/** Whether this run is on CI: `CI` set to anything but empty, `0` or
 * `false` (GitHub sets `true`). */
export function onCi(value: string | undefined): boolean {
  return value !== undefined && !['', '0', 'false'].includes(value.trim().toLowerCase())
}

type Check = 'lcp' | 'interactive' | 'longest'

/** What a retry is reported with (#908): which budgets the first median
 * missed, and the first median of each measured check, so the log shows both
 * values without reading every sample. */
export function retryNote(first: LoadSample, b: TimeBudgets, checks: readonly Check[] = ['lcp', 'interactive', 'longest']): string {
  const ms = (v: number | undefined) => (v === undefined ? 'never' : `${Math.round(v)} ms`)
  const value: Record<Check, string> = {
    lcp: `LCP ${ms(first.lcp)}`,
    interactive: `interactive ${ms(first.tti)}`,
    longest: `longest task ${ms(first.longest)}`,
  }
  return `missed ${timeMisses(first, b, checks).join(', ')}; first medians: ${checks.map((c) => value[c]).join(', ')}`
}
