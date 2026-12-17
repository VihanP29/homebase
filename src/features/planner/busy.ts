/**
 * Extra busy intervals for Planner conflict warnings (ADR-034: the Planner
 * computes event conflicts from both sources on the client).
 *
 * Integration point for the lead: when the Calendar (Agent E) merges, return
 * the day's timed events here, e.g. from the calendar's range query, mapped
 * to `BusyInterval`. Until then the day has no event intervals and the
 * timeline shows only time blocks. Nothing else in the Planner changes.
 */
import type { BusyInterval } from './geometry'

export type BusyState = { intervals: BusyInterval[]; ready: boolean }

const none: BusyState = { intervals: [], ready: true }

export function useBusyIntervals(_date: string): BusyState {
  return none
}
