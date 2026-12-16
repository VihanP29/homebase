import { useEffect, useRef, type ReactNode } from 'react'

/**
 * Overflow menu on a native disclosure: keyboard and screen-reader operable
 * without a custom focus trap. Closes after an action, on Escape and on an
 * outside click.
 */
export function Menu({ label, children, glyph = '⋯' }: { label: string; children: ReactNode; glyph?: string }) {
  const ref = useRef<HTMLDetailsElement>(null)
  useEffect(() => {
    const close = (event: MouseEvent) => {
      if (ref.current?.open && !ref.current.contains(event.target as Node)) ref.current.open = false
    }
    document.addEventListener('mousedown', close)
    return () => document.removeEventListener('mousedown', close)
  }, [])
  return <details ref={ref} className="menu"
    onKeyDown={event => {
      if (event.key === 'Escape' && ref.current?.open) {
        event.stopPropagation()
        ref.current.open = false
        ref.current.querySelector('summary')?.focus()
      }
    }}
    onClick={event => {
      if ((event.target as HTMLElement).closest('.menu-items button')) ref.current!.open = false
    }}>
    <summary className="button icon" aria-label={label} title={label}>{glyph}</summary>
    <div className="menu-items">{children}</div>
  </details>
}
