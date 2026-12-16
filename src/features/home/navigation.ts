import type { NavigationItem } from './contract'

/** Routes that must stay in the sidebar (mirrors `layout::ALWAYS_VISIBLE`). */
export const alwaysVisible: ReadonlySet<string> = new Set(['home', 'settings'])

/**
 * Sidebar entries in saved order. Unknown saved keys are ignored and routes
 * that were never saved follow in their declared order.
 */
export function mergeNavigation<K extends string>(saved: readonly NavigationItem[], routes: readonly K[]): { key: K; hidden: boolean }[] {
  const known = new Set<string>(routes)
  const seen = new Set<string>()
  const result: { key: K; hidden: boolean }[] = []
  for (const item of saved) {
    if (!known.has(item.key) || seen.has(item.key)) continue
    seen.add(item.key)
    result.push({ key: item.key as K, hidden: item.hidden && !alwaysVisible.has(item.key) })
  }
  for (const key of routes) if (!seen.has(key)) result.push({ key, hidden: false })
  return result
}

/** Moves an entry to `to`, clamped; returns the same array when nothing moves. */
export function moveEntry<T>(items: readonly T[], from: number, to: number): readonly T[] {
  const target = Math.max(0, Math.min(items.length - 1, to))
  if (from < 0 || from >= items.length || from === target) return items
  const next = items.slice()
  const [moved] = next.splice(from, 1)
  next.splice(target, 0, moved)
  return next
}
