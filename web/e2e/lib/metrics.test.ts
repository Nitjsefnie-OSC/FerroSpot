import { describe, expect, it } from 'vitest'
import {
  formatBytes,
  heapGrowth,
  LOAD_SAMPLES,
  longestTask,
  maxFrameGap,
  median,
  medianLoad,
  onCi,
  paintedLcp,
  retryNote,
  sampleWithRetry,
  timeBudgets,
  timeMisses,
  timeToInteractive,
  type LoadSample,
  type LongTask,
} from './metrics.ts'

const task = (startTime: number, duration: number): LongTask => ({ startTime, duration })

describe('timeToInteractive', () => {
  const base = { fcp: 400, domContentLoaded: 300, observedUntil: 10_000 }

  it('is first contentful paint when there are no long tasks', () => {
    expect(timeToInteractive({ ...base, longTasks: [] })).toBe(400)
  })

  it('is DOMContentLoaded when that comes after first paint', () => {
    expect(timeToInteractive({ ...base, domContentLoaded: 900, longTasks: [] })).toBe(900)
  })

  it('is the end of the last long task before a quiet window', () => {
    const longTasks = [task(500, 100), task(1000, 200), task(7000, 80)]
    expect(timeToInteractive({ ...base, longTasks })).toBe(1200)
  })

  it('ignores tasks that ended before first paint', () => {
    expect(timeToInteractive({ ...base, longTasks: [task(100, 60)] })).toBe(400)
  })

  it('extends past a task that overlaps first paint', () => {
    expect(timeToInteractive({ ...base, longTasks: [task(350, 150)] })).toBe(500)
  })

  it('sorts tasks by start time', () => {
    const longTasks = [task(3000, 100), task(500, 100)]
    expect(timeToInteractive({ ...base, longTasks })).toBe(3100)
  })

  it('is undefined when the recording ends before a quiet window', () => {
    const longTasks = [task(500, 100), task(4000, 100)]
    expect(timeToInteractive({ ...base, longTasks, observedUntil: 8000 })).toBeUndefined()
  })

  it('honours a custom quiet window', () => {
    const longTasks = [task(500, 100), task(1700, 100)]
    expect(timeToInteractive({ ...base, longTasks, quietMs: 1000 })).toBe(600)
  })
})

describe('longestTask', () => {
  it('is 0 without tasks', () => expect(longestTask([])).toBe(0))
  it('picks the longest', () => expect(longestTask([task(0, 60), task(9, 230)])).toBe(230))
})

describe('maxFrameGap', () => {
  it('is 0 for fewer than two frames', () => {
    expect(maxFrameGap([])).toBe(0)
    expect(maxFrameGap([16])).toBe(0)
  })
  it('finds the longest gap', () => expect(maxFrameGap([0, 16, 33, 150, 166])).toBe(117))
})

describe('heapGrowth', () => {
  it('is 0 with fewer than two samples', () => {
    expect(heapGrowth([])).toBe(0)
    expect(heapGrowth([{ t: 0, bytes: 5 }])).toBe(0)
  })

  it('is 0 when all samples share one time', () => {
    expect(
      heapGrowth([
        { t: 1, bytes: 5 },
        { t: 1, bytes: 9 },
      ]),
    ).toBe(0)
  })

  it('is the trend over the run, not the last sample', () => {
    // Flat at 10 MB with one late spike: the trend barely moves.
    const flat = Array.from({ length: 10 }, (_, i) => ({ t: i * 6, bytes: 10_000_000 }))
    flat[9] = { t: 54, bytes: 14_000_000 }
    expect(heapGrowth(flat)).toBeLessThan(2_500_000)
  })

  it('reports a steady leak in full', () => {
    const leak = Array.from({ length: 11 }, (_, i) => ({ t: i * 60, bytes: 10_000_000 + i * 1e6 }))
    expect(heapGrowth(leak)).toBeCloseTo(10_000_000, -3)
  })
})

describe('formatBytes', () => {
  it.each([
    [512, '512 B'],
    [2048, '2.0 KiB'],
    [3 * 1024 * 1024, '3.00 MiB'],
  ])('%i → %s', (n, s) => expect(formatBytes(n)).toBe(s))
})

describe('paintedLcp (#571)', () => {
  it('passes a recorded paint through', () => {
    expect(paintedLcp(1840, 'dashboard')).toBe(1840)
  })

  it('fails a load with no paint outside the status bar, naming the route', () => {
    // recordTimings drops the status bar's entries and keeps 0 when the
    // status bar was the largest paint: that load must fail, not pass.
    expect(() => paintedLcp(0, 'settings-mqtt')).toThrow('settings-mqtt: no largest contentful paint outside the status bar was recorded')
    expect(() => paintedLcp(Number.NaN, 'about')).toThrow(/^about: /)
  })
})

describe('median', () => {
  it('takes the middle value, whatever the order', () => {
    expect(median([2560, 2300, 2400])).toBe(2400)
    expect(median([5])).toBe(5)
  })

  it('averages the two middle values of an even count, and is NaN for none', () => {
    expect(median([1, 4, 2, 3])).toBe(2.5)
    expect(median([])).toBeNaN()
  })
})

describe('medianLoad (#253)', () => {
  const load = (lcp: number, tti: number | undefined, longest: number, total: number): LoadSample => ({
    lcp,
    tti,
    longest,
    total,
  })

  it('takes each timing\'s own median and the most bytes', () => {
    // One slow runner sample no longer decides the result.
    const m = medianLoad([load(2300, 2200, 80, 360_000), load(2900, 2800, 190, 372_000), load(2400, 2250, 90, 361_000)])
    expect(m).toEqual({ lcp: 2400, tti: 2250, longest: 90, total: 372_000 })
  })

  it('has an interactive time only when most loads had one', () => {
    expect(medianLoad([load(1, 2000, 0, 0), load(1, undefined, 0, 0), load(1, 3000, 0, 0)]).tti).toBe(3000)
    expect(medianLoad([load(1, 2000, 0, 0), load(1, undefined, 0, 0), load(1, undefined, 0, 0)]).tti).toBeUndefined()
  })
})

describe('the CI allowance and the retry of a miss (#908)', () => {
  const load = { lcpMs: 2500, interactiveMs: 3500, longTaskMs: 200 }
  const at = (lcp: number, ...rest: [tti?: number | undefined, longest?: number]): LoadSample => ({
    lcp,
    tti: rest.length > 0 ? rest[0] : 1000,
    longest: rest[1] ?? 50,
    total: 1,
  })

  it('keeps the device budgets off CI, and adds the allowance on it, rounded up', () => {
    expect(timeBudgets(load, false, 0.1)).toEqual(load)
    expect(timeBudgets(load, true, 0.1)).toEqual({ lcpMs: 2750, interactiveMs: 3850, longTaskMs: 220 })
    expect(timeBudgets({ lcpMs: 1001, interactiveMs: 1, longTaskMs: 3 }, true, 0.1)).toEqual({ lcpMs: 1102, interactiveMs: 2, longTaskMs: 4 })
  })

  it('names each missed time budget, a load that never became interactive as a miss, and only the checks asked for', () => {
    expect(timeMisses(at(2500, 3500, 200), load)).toEqual([])
    expect(timeMisses(at(2501, 3501, 201), load)).toEqual(['lcp', 'interactive', 'longest'])
    expect(timeMisses(at(100, undefined), load)).toEqual(['interactive'])
    expect(timeMisses(at(2600, undefined), load, ['lcp', 'longest'])).toEqual(['lcp'])
  })

  it('takes LOAD_SAMPLES loads, and no more while their median is within budget', async () => {
    const seen: number[] = []
    const run = await sampleWithRetry(async (n) => (seen.push(n), at(1000 + n)), (m) => timeMisses(m, load))
    expect(seen).toEqual([1, 2, 3].slice(0, LOAD_SAMPLES))
    expect(run).toMatchObject({ retried: false, first: run.final })
    expect(run.samples).toHaveLength(LOAD_SAMPLES)
  })

  it('loads as many again after a miss and checks the median of all, reporting the first', async () => {
    // A slow stretch: the first loads miss, the next ones don't.
    const lcp = [2600, 2700, 2650, 1800, 1900, 1850]
    const seen: number[] = []
    const run = await sampleWithRetry(async (n) => (seen.push(n), at(lcp[n - 1]!)), (m) => timeMisses(m, load))
    expect(seen).toEqual([1, 2, 3, 4, 5, 6])
    expect(run.retried).toBe(true)
    expect(run.first.lcp).toBe(2650)
    expect(run.final.lcp).toBe((1900 + 2600) / 2)
    expect(timeMisses(run.final, load)).toEqual([])
    // A real regression misses both times.
    const slow = await sampleWithRetry(async () => at(3000), (m) => timeMisses(m, load))
    expect([slow.retried, timeMisses(slow.final, load)]).toEqual([true, ['lcp']])
  })
})

describe('what a run reports about CI and a retry (#908 follow-up)', () => {
  const b = { lcpMs: 2500, interactiveMs: 3500, longTaskMs: 200 }

  it('treats CI as set only for a value other than empty, 0 or false', () => {
    for (const v of ['true', '1', 'yes', 'TRUE']) expect(onCi(v)).toBe(true)
    for (const v of [undefined, '', ' ', '0', 'false', 'False']) expect(onCi(v)).toBe(false)
  })

  it('names the missed budgets and the first median of each measured check', () => {
    expect(retryNote({ lcp: 2600.4, tti: 3600, longest: 120, total: 1 }, b)).toBe(
      'missed lcp, interactive; first medians: LCP 2600 ms, interactive 3600 ms, longest task 120 ms',
    )
    expect(retryNote({ lcp: 100, tti: undefined, longest: 250, total: 1 }, b)).toBe(
      'missed interactive, longest; first medians: LCP 100 ms, interactive never, longest task 250 ms',
    )
    // The i18n check measures no interactive time: left out.
    expect(retryNote({ lcp: 2600, tti: 0, longest: 210, total: 0 }, b, ['lcp', 'longest'])).toBe(
      'missed lcp, longest; first medians: LCP 2600 ms, longest task 210 ms',
    )
  })
})
