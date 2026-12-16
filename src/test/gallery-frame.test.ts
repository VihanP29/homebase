import { describe, expect, it } from 'vitest'
import { p95FrameInterval } from '../dev/FrameSample'

describe('gallery frame interval summary', () => {
  it('uses the nearest rank and preserves sample order', () => {
    const samples = [30, ...Array<number>(19).fill(16)]
    expect(p95FrameInterval(samples)).toBe(16)
    expect(samples[0]).toBe(30)
  })

  it('distinguishes an empty sample from a single frame interval', () => {
    expect(p95FrameInterval([])).toBeUndefined()
    expect(p95FrameInterval([18])).toBe(18)
  })
})
