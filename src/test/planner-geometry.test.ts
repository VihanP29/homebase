import { describe, expect, it } from 'vitest'
import type { TimeBlock } from '../features/schedule/contracts'
import {
  applyStep, blockSpan, dropStart, findConflicts, keyStep, lanes, minutesToPx, moveSpan, nextFreeSlot, placementOf, pxToMinutes,
  resizeSpan, snapMinute, taskDuration, type LocalReader,
} from '../features/planner/geometry'

// Synthetic UTC reader so tests do not depend on the machine's zone.
const utc: LocalReader = ms => {
  const date = new Date(ms)
  return { date: date.toISOString().slice(0, 10), minute: date.getUTCHours() * 60 + date.getUTCMinutes() }
}
const at = (date: string, minute: number) => Date.parse(`${date}T00:00:00Z`) + minute * 60_000
const block = (id: string, start: number, minutes: number, extra: Partial<TimeBlock> = {}): TimeBlock => ({
  id, title: id, taskId: null, areaId: null, kind: 'personal', startMs: at('2027-01-13', start), endMs: at('2027-01-13', start + minutes),
  timeZone: 'UTC', localDate: '2027-01-13', startTime: '00:00', durationMinutes: minutes, notes: '', status: 'planned', revision: 0, ...extra,
})

describe('timeline geometry', () => {
  it('converts minutes and pixels at 56 px per hour and snaps to 15 minutes', () => {
    expect(minutesToPx(60)).toBe(56)
    expect(pxToMinutes(28)).toBe(30)
    expect(snapMinute(637)).toBe(630)
    expect(snapMinute(638)).toBe(645)
    expect(snapMinute(-20)).toBe(0)
    expect(snapMinute(1500)).toBe(1440)
  })

  it('places blocks on the viewed date and clips blocks crossing midnight', () => {
    expect(blockSpan(block('a', 540, 90), '2027-01-13', utc)).toEqual({ start: 540, end: 630 })
    const late = block('b', 23 * 60, 120)
    expect(blockSpan(late, '2027-01-13', utc)).toEqual({ start: 1380, end: 1440 })
    expect(blockSpan(late, '2027-01-14', utc)).toEqual({ start: 0, end: 60 })
    expect(blockSpan(block('c', 540, 60), '2027-01-14', utc)).toBeNull()
    const toMidnight = block('d', 1380, 60)
    expect(blockSpan(toMidnight, '2027-01-14', utc)).toBeNull()
  })

  it('moves and resizes by drag deltas with snapping and bounds', () => {
    const span = { start: 540, end: 600 }
    expect(moveSpan(span, minutesToPx(20))).toEqual({ start: 555, end: 615 })
    expect(moveSpan(span, minutesToPx(-1000))).toEqual({ start: 0, end: 60 })
    expect(moveSpan(span, minutesToPx(2000))).toEqual({ start: 1380, end: 1440 })
    expect(resizeSpan(span, minutesToPx(37))).toEqual({ start: 540, end: 630 })
    expect(resizeSpan(span, minutesToPx(-200))).toEqual({ start: 540, end: 555 })
    expect(dropStart(minutesToPx(9 * 60 + 7), 60)).toBe(540)
    expect(dropStart(minutesToPx(23 * 60 + 50), 60)).toBe(1380)
    expect(taskDuration(null)).toBe(60)
    expect(taskDuration(20)).toBe(30)
    expect(taskDuration(600)).toBe(240)
    expect(placementOf({ start: 615, end: 705 }, '2027-01-13', 'UTC')).toEqual({ date: '2027-01-13', startTime: '10:15', durationMinutes: 90, timeZone: 'UTC' })
  })

  it('lays overlapping blocks side by side', () => {
    const result = lanes([
      { id: 'a', span: { start: 540, end: 600 } },
      { id: 'b', span: { start: 570, end: 630 } },
      { id: 'c', span: { start: 600, end: 660 } },
      { id: 'd', span: { start: 700, end: 720 } },
    ])
    expect(result.get('a')).toEqual({ lane: 0, lanes: 2 })
    expect(result.get('b')).toEqual({ lane: 1, lanes: 2 })
    expect(result.get('c')).toEqual({ lane: 0, lanes: 2 })
    expect(result.get('d')).toEqual({ lane: 0, lanes: 1 })
  })
})

describe('conflict detection', () => {
  it('warns on half-open overlaps with blocks and extra busy intervals, ignoring skipped blocks', () => {
    const blocks = [block('Lecture', 540, 75), block('Gym', 600, 60), block('Lunch', 720, 60), block('Skipped', 540, 60, { status: 'skipped' })]
    const event = { id: 'e1', title: 'Dentist', startMs: at('2027-01-13', 750), endMs: at('2027-01-13', 780), source: 'event' as const }
    const conflicts = findConflicts(blocks, [event])
    expect(conflicts.get('Lecture')).toEqual(['Gym'])
    expect(conflicts.get('Gym')).toEqual(['Lecture'])
    expect(conflicts.get('Lunch')).toEqual(['Dentist'])
    expect(conflicts.has('Skipped')).toBe(false)
    expect(findConflicts([block('A', 540, 60), block('B', 600, 60)]).size).toBe(0)
  })
})

describe('keyboard scheduling', () => {
  it('maps arrows to moves and Shift+arrows to resizes', () => {
    expect(keyStep({ key: 'ArrowDown', shiftKey: false })).toEqual({ kind: 'move', minutes: 15 })
    expect(keyStep({ key: 'ArrowUp', shiftKey: true })).toEqual({ kind: 'resize', minutes: -15 })
    expect(keyStep({ key: 'ArrowDown', shiftKey: false, altKey: true })).toEqual({ kind: 'move', minutes: 60 })
    expect(keyStep({ key: 'Enter', shiftKey: false })).toBeNull()
    const span = { start: 540, end: 600 }
    expect(applyStep(span, { kind: 'move', minutes: 15 })).toEqual({ start: 555, end: 615 })
    expect(applyStep(span, { kind: 'resize', minutes: -15 })).toEqual({ start: 540, end: 585 })
    expect(applyStep({ start: 540, end: 555 }, { kind: 'resize', minutes: -15 })).toEqual({ start: 540, end: 555 })
  })

  it('finds the next free grid slot inside the available window first', () => {
    const window = { start: 540, end: 1080 }
    const busy = [{ start: 540, end: 600 }, { start: 615, end: 720 }]
    expect(nextFreeSlot(busy, 15, 0, window)).toBe(600)
    expect(nextFreeSlot(busy, 30, 0, window)).toBe(720)
    expect(nextFreeSlot(busy, 30, 727, window)).toBe(735)
    expect(nextFreeSlot([{ start: 540, end: 1080 }], 60, 0, window)).toBe(1080)
    expect(nextFreeSlot([{ start: 0, end: 1440 }], 15, 0, window)).toBeNull()
  })
})
