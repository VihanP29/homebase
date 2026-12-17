import { describe, expect, it } from 'vitest'
import { isBlockResult, isTimeBlock, type TimeBlock } from '../features/schedule/contracts'
import { mergeBlock } from '../features/schedule/query'
import { addDays, addMonths, daysBetween, isLocalDate, isWallTime, minutesOf, overlaps, snap, startOfWeek, timeOf } from '../lib/time'

const block: TimeBlock = {
  id: '6f1c2a40-0000-4000-8000-000000000001', title: 'Finish HW6', taskId: null, areaId: null, kind: 'focus',
  startMs: 1_800_000_000_000, endMs: 1_800_003_600_000, timeZone: 'America/New_York', localDate: '2027-01-13',
  startTime: '10:30', durationMinutes: 60, notes: '', status: 'planned', revision: 0,
}

describe('shared time helpers', () => {
  it('validates local dates and wall times strictly', () => {
    expect(isLocalDate('2028-02-29')).toBe(true)
    expect(isLocalDate('2027-02-29')).toBe(false)
    expect(isWallTime('23:59')).toBe(true)
    expect(isWallTime('24:00')).toBe(false)
  })

  it('does calendar arithmetic without crossing DST edges', () => {
    expect(addDays('2027-03-13', 1)).toBe('2027-03-14')
    expect(addDays('2027-03-14', 1)).toBe('2027-03-15')
    expect(daysBetween('2027-03-01', '2027-04-01')).toBe(31)
    expect(addMonths('2027-01-31', 1)).toBe('2027-02-01')
    expect(startOfWeek('2027-01-13')).toBe('2027-01-10')
    expect(startOfWeek('2027-01-13', 1)).toBe('2027-01-11')
  })

  it('converts, snaps and overlaps minutes half-open', () => {
    expect(minutesOf('10:30')).toBe(630)
    expect(timeOf(630)).toBe('10:30')
    expect(timeOf(2000)).toBe('23:59')
    expect(snap(637)).toBe(630)
    expect(snap(638)).toBe(645)
    expect(overlaps({ startMs: 0, endMs: 10 }, { startMs: 10, endMs: 20 })).toBe(false)
    expect(overlaps({ startMs: 0, endMs: 11 }, { startMs: 10, endMs: 20 })).toBe(true)
  })
})

describe('time block contract', () => {
  it('accepts valid blocks and results and rejects malformed ones', () => {
    expect(isTimeBlock(block)).toBe(true)
    expect(isBlockResult({ block, conflicts: [], changed: true, taskChanged: false })).toBe(true)
    expect(isTimeBlock({ ...block, kind: 'meeting' })).toBe(false)
    expect(isTimeBlock({ ...block, endMs: block.startMs })).toBe(false)
    expect(isTimeBlock({ ...block, startTime: '9:00' })).toBe(false)
  })

  it('merges confirmed blocks without regressing revisions', () => {
    const newer = { ...block, revision: 2, startTime: '11:00' }
    expect(mergeBlock([newer], { ...block, revision: 1 })).toEqual([newer])
    expect(mergeBlock([block], newer)).toEqual([newer])
    expect(mergeBlock(undefined, newer)).toBeUndefined()
  })
})

describe('planner busy adapter', () => {
  it('maps timed calendar occurrences and ignores all-day ones', async () => {
    const { eventIntervals } = await import('../features/planner/busy')
    const base = {
      eventId: '6f1c2a40-0000-4000-8000-000000000002', occurrenceDate: '2027-01-13', title: 'COMP 301 Lecture', notes: '', location: '',
      areaId: null, taskId: null, timeZone: 'America/New_York', startDate: '2027-01-13', endDate: '2027-01-13',
      recurring: false, overridden: false, revision: 0,
    }
    const intervals = eventIntervals([
      { ...base, allDay: false, startTime: '09:00', endTime: '10:15', startMs: 1, endMs: 2 },
      { ...base, allDay: true, startTime: null, endTime: null, startMs: null, endMs: null },
    ])
    expect(intervals).toEqual([{ id: `${base.eventId}:2027-01-13`, title: 'COMP 301 Lecture', startMs: 1, endMs: 2, source: 'event' }])
  })
})

describe('error notice text', () => {
  it('names a locked or busy profile instead of an unreachable database', async () => {
    const { errorMessage } = await import('../components/ui')
    expect(errorMessage({ code: 'unavailable', retryable: true })).toMatch(/already open/)
    expect(errorMessage({ code: 'unavailable', retryable: false })).toMatch(/couldn’t reach its local database/)
  })
})
