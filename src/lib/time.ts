/**
 * Shared time helpers (lead-owned M2 contract, mirrors `src-tauri/src/time.rs`).
 * Local dates are `YYYY-MM-DD`, wall times `HH:MM`, instants epoch ms (UTC).
 * Rust resolves wall time to instants (DST gaps move forward, folds take the
 * earlier offset); the client only formats and does calendar arithmetic.
 */

const pad = (value: number) => String(value).padStart(2, '0')
const datePattern = /^\d{4}-\d{2}-\d{2}$/
const timePattern = /^([01]\d|2[0-3]):[0-5]\d$/

export const isLocalDate = (value: unknown): value is string =>
  typeof value === 'string' && datePattern.test(value) && formatDate(parseDate(value)) === value
export const isWallTime = (value: unknown): value is string => typeof value === 'string' && timePattern.test(value)

/** The system IANA zone, sent with every range query and placement. */
export function systemZone(): string {
  try {
    return Intl.DateTimeFormat().resolvedOptions().timeZone || 'UTC'
  } catch {
    return 'UTC'
  }
}

/** Local calendar date at noon, so arithmetic never crosses a DST edge. */
export function parseDate(value: string): Date {
  const [year, month, day] = value.split('-').map(Number)
  return new Date(year, month - 1, day, 12)
}

export function formatDate(date: Date): string {
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`
}

export const today = (now = new Date()) => formatDate(now)

export function addDays(value: string, days: number): string {
  const date = parseDate(value)
  date.setDate(date.getDate() + days)
  return formatDate(date)
}

/** Monday-first by default (DESIGN_SYSTEM calendar uses Sunday; pass 0). */
export function startOfWeek(value: string, weekStartsOn: 0 | 1 = 0): string {
  const date = parseDate(value)
  const shift = (date.getDay() - weekStartsOn + 7) % 7
  return addDays(value, -shift)
}

export const startOfMonth = (value: string) => `${value.slice(0, 7)}-01`

export function addMonths(value: string, months: number): string {
  const date = parseDate(startOfMonth(value))
  date.setMonth(date.getMonth() + months)
  return formatDate(date)
}

export function daysBetween(from: string, to: string): number {
  return Math.round((parseDate(to).getTime() - parseDate(from).getTime()) / 86_400_000)
}

export function minutesOf(time: string): number {
  return Number(time.slice(0, 2)) * 60 + Number(time.slice(3, 5))
}

export function timeOf(minutes: number): string {
  const clamped = Math.max(0, Math.min(23 * 60 + 59, Math.round(minutes)))
  return `${pad(Math.floor(clamped / 60))}:${pad(clamped % 60)}`
}

/** Snap minutes to a step (default 15) for drag and keyboard scheduling. */
export const snap = (minutes: number, step = 15) => Math.round(minutes / step) * step

/** Wall time of an instant in the current (system) zone. */
export function wallTimeOf(instantMs: number): string {
  const date = new Date(instantMs)
  return `${pad(date.getHours())}:${pad(date.getMinutes())}`
}

const timeFormat = new Intl.DateTimeFormat(undefined, { hour: 'numeric', minute: '2-digit' })
const dayFormat = new Intl.DateTimeFormat(undefined, { weekday: 'short', month: 'short', day: 'numeric' })

export const formatInstant = (instantMs: number) => timeFormat.format(new Date(instantMs))
export const formatWallTime = (time: string) => timeFormat.format(new Date(2000, 0, 1, Number(time.slice(0, 2)), Number(time.slice(3, 5))))
export const formatDay = (value: string) => dayFormat.format(parseDate(value))

/** Half-open overlap, matching `time::Interval::overlaps`. */
export const overlaps = (a: { startMs: number; endMs: number }, b: { startMs: number; endMs: number }) =>
  a.startMs < b.endMs && b.startMs < a.endMs
