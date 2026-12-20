import { useEffect, useState } from 'react'

/**
 * Workspace routes (lead-owned contract). Hash form: `#<route>` or
 * `#<route>/<param>`, e.g. `#tasks/<taskId>` opens a task's inspector,
 * `#inbox/<itemId>` selects a capture, `#notes/<noteId>` opens a note,
 * `#planner/<YYYY-MM-DD>` opens a day and `#calendar/<YYYY-MM-DD>` focuses a date.
 * `#projects/<projectId>` opens a project, `#boards/<boardId>` opens any board
 * (project board, sub-board or custom space) and `#library/<resourceId>` a resource.
 * `#learning/<topicId>` opens a topic, `#explore/<itemId>` an Explore item and
 * `#free-time` the Free-Time Mode chooser.
 * M5: `#journal/<entryId>` (or `#journal/day/<YYYY-MM-DD>`), `#timeline`, `#weekly-reset/<reviewId>`,
 * `#goals/<goalId>` and `#goals/habit/<habitId>`.
 * M6: `#finances` (`#finances/<tab>`, `#finances/transaction/<id>`, `#finances/bill/<id>`) and
 * `#shopping` (`#shopping/<collection>`, `#shopping/item/<id>`).
 */
export const routes = [
  { id: 'home', label: 'Home', glyph: '⌂' },
  { id: 'inbox', label: 'Inbox', glyph: '⇣' },
  { id: 'tasks', label: 'Tasks', glyph: '☑' },
  { id: 'planner', label: 'Planner', glyph: '◷' },
  { id: 'calendar', label: 'Calendar', glyph: '▦' },
  { id: 'projects', label: 'Projects', glyph: '◈' },
  { id: 'boards', label: 'Boards', glyph: '▱' },
  { id: 'library', label: 'Library', glyph: '▤' },
  { id: 'learning', label: 'Learning', glyph: '◎' },
  { id: 'explore', label: 'Explore', glyph: '✦' },
  { id: 'free-time', label: 'Free Time', glyph: '☼' },
  { id: 'journal', label: 'Journal', glyph: '✍' },
  { id: 'timeline', label: 'Timeline', glyph: '⋮' },
  { id: 'weekly-reset', label: 'Weekly Reset', glyph: '↻' },
  { id: 'goals', label: 'Goals', glyph: '◉' },
  { id: 'finances', label: 'Finances', glyph: '¤' },
  { id: 'shopping', label: 'Shopping', glyph: '⊞' },
  { id: 'notes', label: 'Notes', glyph: '✎' },
  { id: 'settings', label: 'Settings', glyph: '⚙' },
] as const

export type RouteId = typeof routes[number]['id'] | 'gallery'
export type Location = { route: RouteId; param: string | null }

const known = new Set<string>(routes.map(route => route.id))

export function parseHash(hash: string, allowGallery = import.meta.env.DEV): Location {
  const [head, ...rest] = hash.replace(/^#/, '').split('/')
  const param = rest.length > 0 && rest.join('/') !== '' ? decodeURIComponent(rest.join('/')) : null
  if (known.has(head)) return { route: head as RouteId, param }
  if (allowGallery && head === 'gallery') return { route: 'gallery', param: null }
  return { route: 'home', param: null }
}

export function href(route: RouteId, param?: string | null): string {
  return param ? `#${route}/${encodeURIComponent(param)}` : `#${route}`
}

export function navigate(route: RouteId, param?: string | null) {
  location.hash = href(route, param)
}

export function useLocation(): Location {
  const [current, setCurrent] = useState(() => parseHash(location.hash))
  useEffect(() => {
    const update = () => setCurrent(parseHash(location.hash))
    window.addEventListener('hashchange', update)
    return () => window.removeEventListener('hashchange', update)
  }, [])
  return current
}

export const routeLabel = (route: RouteId) =>
  route === 'gallery' ? 'Development gallery' : routes.find(item => item.id === route)!.label

/** App-wide command events (palette, shortcuts) without a shared store. */
export const appEvents = {
  openPalette: 'homebase:open-palette',
  openCapture: 'homebase:open-capture',
} as const
