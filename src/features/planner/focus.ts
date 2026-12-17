/** Focus timer math (pure; tested in src/test/planner.test.ts). */
import type { FocusMode, FocusSession } from './contracts'

export type Preset = { mode: FocusMode; label: string; minutes: number }

/** Preset modes offered by every focus control (page, card and widget). */
export const presets: readonly Preset[] = [
  { mode: 'pomodoro', label: 'Focus', minutes: 25 },
  { mode: 'deep_work', label: 'Deep work', minutes: 50 },
  { mode: 'short_break', label: 'Short break', minutes: 5 },
  { mode: 'long_break', label: 'Long break', minutes: 15 },
]

export const presetOf = (mode: FocusMode) => presets.find(preset => preset.mode === mode) ?? presets[0]
export const isActive = (session: FocusSession | null | undefined): session is FocusSession =>
  !!session && (session.state === 'running' || session.state === 'paused')

/** Focused milliseconds as of `now` (matches `focus::focused_ms` in Rust). */
export function elapsedMs(session: Pick<FocusSession, 'startedAt' | 'pausedAt' | 'pausedMs' | 'endedAt'>, now: number): number {
  const end = session.endedAt ?? session.pausedAt ?? now
  return Math.max(0, end - session.startedAt - session.pausedMs)
}

export function remainingMs(session: Pick<FocusSession, 'startedAt' | 'pausedAt' | 'pausedMs' | 'endedAt' | 'plannedMinutes'>, now: number): number {
  return Math.max(0, session.plannedMinutes * 60_000 - elapsedMs(session, now))
}

/** Whether a running session's timer has run out and should be finished. */
export const isDue = (session: FocusSession, now: number) => session.state === 'running' && remainingMs(session, now) === 0

/** `25:00`, or `1:05:00` past an hour. Rounds up so the clock never shows 0 early. */
export function formatClock(ms: number): string {
  const total = Math.ceil(Math.max(0, ms) / 1000)
  const hours = Math.floor(total / 3600)
  const minutes = Math.floor((total % 3600) / 60)
  const seconds = total % 60
  const pad = (value: number) => String(value).padStart(2, '0')
  return hours > 0 ? `${hours}:${pad(minutes)}:${pad(seconds)}` : `${pad(minutes)}:${pad(seconds)}`
}

/** Planned versus actual focus minutes over finished work sessions. */
export function focusTotals(sessions: FocusSession[]) {
  const work = sessions.filter(session => (session.mode === 'pomodoro' || session.mode === 'deep_work') && session.state !== 'skipped')
  return {
    sessions: work.length,
    plannedMinutes: work.reduce((sum, session) => sum + session.plannedMinutes, 0),
    actualMinutes: work.reduce((sum, session) => sum + session.actualMinutes, 0),
  }
}
