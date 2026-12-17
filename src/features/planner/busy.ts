/**
 * Extra busy intervals for Planner conflict warnings (ADR-034: the Planner
 * computes event conflicts from both sources on the client). Timed calendar
 * occurrences of the day come from the Calendar's own range query, so the
 * Planner, Calendar and Home share one cached record set.
 */
import { useOccurrences } from '../calendar/query'
import type { Occurrence } from '../calendar/contracts'
import { addDays } from '../../lib/time'
import type { BusyInterval } from './geometry'

export type BusyState = { intervals: BusyInterval[]; ready: boolean }

/** Timed occurrences become busy intervals; all-day events do not block time. */
export function eventIntervals(occurrences: readonly Occurrence[]): BusyInterval[] {
  return occurrences.flatMap(occurrence => occurrence.allDay || occurrence.startMs === null || occurrence.endMs === null
    ? []
    : [{ id: `${occurrence.eventId}:${occurrence.occurrenceDate}`, title: occurrence.title, startMs: occurrence.startMs, endMs: occurrence.endMs, source: 'event' as const }])
}

export function useBusyIntervals(date: string): BusyState {
  const query = useOccurrences(date, addDays(date, 1))
  // A failed calendar read must not block planning: show blocks only.
  return { intervals: query.data ? eventIntervals(query.data.occurrences) : [], ready: !query.isPending }
}
