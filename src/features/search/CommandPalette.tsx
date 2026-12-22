// Owner: Agent D. Mounted once by App; opens on Cmd+K (Ctrl+K elsewhere) or the appEvents.openPalette event.
import { useEffect, useId, useMemo, useReducer, useRef, useState, type KeyboardEvent as ReactKeyboardEvent } from 'react'
import { appEvents, navigate, parseHash, type RouteId } from '../../app/routes'
import { Button, ErrorNotice } from '../../components/ui'
import type { Segment } from './contracts'
import { boundedQuery, hasTerms } from './contracts'
import { useCreateTask } from '../tasks/query'
import {
  buildSections, flatten, initialPalette, isMacPlatform, isNavigationKey, isPaletteShortcut, maxTitleChars,
  paletteReducer, type PaletteCommand, type PaletteOption,
} from './palette'
import { useDebounced, useSearch, useSearchEvents } from './query'
import './palette.css'

const mac = typeof navigator !== 'undefined' && isMacPlatform(navigator.platform || navigator.userAgent)
const shortcutLabel = mac ? '⌘K' : 'Ctrl+K'

/** Text with matched terms in <mark>. Content is rendered as text, never HTML. */
function Highlighted({ segments }: { segments: Segment[] }) {
  return <>{segments.map((segment, index) => segment.highlight
    ? <mark key={index}>{segment.text}</mark>
    : <span key={index}>{segment.text}</span>)}</>
}

export default function CommandPalette() {
  const [open, setOpen] = useState(false)
  const returnFocus = useRef<HTMLElement | null>(null)

  useEffect(() => {
    const show = () => {
      setOpen(current => {
        if (!current) returnFocus.current = document.activeElement instanceof HTMLElement ? document.activeElement : null
        return true
      })
    }
    const onKey = (event: KeyboardEvent) => {
      if (!isPaletteShortcut(event, mac)) return
      event.preventDefault()
      show()
    }
    window.addEventListener('keydown', onKey)
    window.addEventListener(appEvents.openPalette, show)
    return () => {
      window.removeEventListener('keydown', onKey)
      window.removeEventListener(appEvents.openPalette, show)
    }
  }, [])

  const close = (restoreFocus = true) => {
    setOpen(false)
    const target = returnFocus.current
    returnFocus.current = null
    // After unmount so focus does not land inside the removed dialog.
    if (restoreFocus) window.setTimeout(() => { if (target?.isConnected) target.focus() }, 0)
  }

  return open ? <PaletteDialog onClose={close} /> : null
}

function PaletteDialog({ onClose }: { onClose: (restoreFocus?: boolean) => void }) {
  const id = useId()
  const dialog = useRef<HTMLDivElement>(null)
  const input = useRef<HTMLInputElement>(null)
  const list = useRef<HTMLUListElement>(null)
  const [text, setText] = useState('')
  const [state, dispatch] = useReducer(paletteReducer, initialPalette)
  const debounced = useDebounced(text)
  const searchable = hasTerms(boundedQuery(debounced))
  const search = useSearch(debounced)
  useSearchEvents(true)
  const create = useCreateTask()
  // One client id per typed title, so a retry after a lost reply is idempotent.
  const pendingCreate = useRef<{ title: string; id: string } | null>(null)

  const results = searchable ? search.data : undefined
  const sections = useMemo(() => buildSections(text, results), [text, results])
  const options = useMemo(() => flatten(sections), [sections])
  const optionId = (index: number) => `${id}-option-${index}`

  useEffect(() => { input.current?.focus() }, [])
  useEffect(() => { dispatch({ type: 'count', count: options.length }) }, [options.length])
  useEffect(() => {
    list.current?.querySelector(`#${CSS.escape(optionId(state.active))}`)?.scrollIntoView({ block: 'nearest' })
  })

  const openWorkspace = (route: RouteId, param?: string | null) => {
    // Cross-workspace navigation announces the destination via its heading.
    onClose(parseHash(location.hash).route === route)
    navigate(route, param)
  }

  const run = (command: PaletteCommand) => {
    switch (command.type) {
      case 'create-task': {
        if (create.isPending) return
        const previous = pendingCreate.current
        const attempt = previous?.title === command.title ? previous : { title: command.title, id: crypto.randomUUID() }
        pendingCreate.current = attempt
        create.mutate({ id: attempt.id, title: attempt.title }, {
          onSuccess: task => {
            pendingCreate.current = null
            openWorkspace('tasks', task.id)
          },
        })
        return
      }
      case 'capture':
        onClose()
        window.dispatchEvent(new CustomEvent(appEvents.openCapture, { detail: { text: command.text } }))
        return
      case 'navigate':
        openWorkspace(command.route, command.param)
    }
  }

  const choose = (option: PaletteOption | undefined) => { if (option) run(option.command) }

  const onKeyDown = (event: ReactKeyboardEvent<HTMLDivElement>) => {
    if (event.key === 'Escape') {
      event.preventDefault()
      onClose()
      return
    }
    if (event.key === 'Tab') {
      // Focus trap: cycle within the dialog.
      const focusable = Array.from(dialog.current?.querySelectorAll<HTMLElement>('input, button:not(:disabled)') ?? [])
      if (focusable.length === 0) return
      const index = focusable.indexOf(document.activeElement as HTMLElement)
      const next = event.shiftKey ? (index <= 0 ? focusable.length - 1 : index - 1) : (index + 1) % focusable.length
      event.preventDefault()
      focusable[next].focus()
      return
    }
    if (event.target !== input.current || event.nativeEvent.isComposing) return
    if (isNavigationKey(event.key)) {
      event.preventDefault()
      dispatch({ type: 'key', key: event.key })
    } else if (event.key === 'Enter') {
      event.preventDefault()
      choose(options[state.active])
    }
  }

  let index = -1
  const statusText = !searchable ? (text.trim() === '' ? 'Type to search tasks.' : 'Type letters or numbers to search.')
    : search.isPending ? 'Searching…'
      : search.isError ? null
        : results && results.length === 0 ? `No matches for “${boundedQuery(debounced)}”.`
          : `${results?.length ?? 0} ${results?.length === 1 ? 'result' : 'results'}${search.isFetching ? ', updating…' : ''}`

  return <div className="palette-backdrop" onMouseDown={event => { if (event.target === event.currentTarget) onClose() }}>
    <div ref={dialog} className="palette" role="dialog" aria-modal="true" aria-labelledby={`${id}-title`} onKeyDown={onKeyDown}>
      <h2 id={`${id}-title`} className="sr-only">Command palette</h2>
      <div className="palette-search">
        <span aria-hidden="true" className="palette-search-icon">⌕</span>
        <label htmlFor={`${id}-input`} className="sr-only">Search Homebase or type a command</label>
        <input ref={input} id={`${id}-input`} type="text" value={text} maxLength={maxTitleChars}
          placeholder="Search Homebase…" autoComplete="off" spellCheck={false}
          role="combobox" aria-expanded="true" aria-autocomplete="list" aria-controls={`${id}-list`}
          aria-activedescendant={options.length > 0 ? optionId(state.active) : undefined}
          onChange={event => { setText(event.target.value); dispatch({ type: 'query' }); create.reset() }} />
        <kbd className="palette-kbd" aria-hidden="true">{shortcutLabel}</kbd>
      </div>
      <ul ref={list} id={`${id}-list`} role="listbox" aria-label="Commands and results" className="palette-list">
        {sections.map(section => <li key={section.id} role="presentation">
          <ul role="group" aria-labelledby={`${id}-${section.id}`}>
            <li role="presentation" id={`${id}-${section.id}`} className="palette-section">{section.label}</li>
            {section.options.map(option => {
              index += 1
              const current = index
              const active = current === state.active
              const busy = option.command.type === 'create-task' && create.isPending
              return <li key={option.key} id={optionId(current)} role="option" aria-selected={active}
                aria-disabled={busy || undefined}
                className={active ? 'palette-option active' : 'palette-option'}
                onMouseMove={() => { if (!active) dispatch({ type: 'hover', index: current }) }}
                onMouseDown={event => event.preventDefault()}
                onClick={() => choose(option)}>
                <span className="palette-option-text">
                  <span className="palette-option-label"><Highlighted segments={option.labelSegments} /></span>
                  {option.detail && <span className="palette-option-detail"><Highlighted segments={option.detail} /></span>}
                </span>
                <span className="palette-option-kind">{busy ? 'Creating…' : option.kind}</span>
                {active && <kbd className="palette-kbd" aria-hidden="true">↵</kbd>}
              </li>
            })}
          </ul>
        </li>)}
      </ul>
      <div className="palette-footer">
        {create.isError && <ErrorNotice error={create.error}>
          <Button onClick={() => choose(options.find(option => option.command.type === 'create-task'))}>Retry create</Button>
        </ErrorNotice>}
        {searchable && search.isError && <ErrorNotice error={search.error}>
          <Button onClick={() => { void search.refetch() }}>Retry search</Button>
        </ErrorNotice>}
        <p className="palette-status small muted" role="status" aria-live="polite">{statusText}</p>
        <p className="palette-hints small muted" aria-hidden="true">
          <span><kbd>↑</kbd><kbd>↓</kbd> move</span>
          <span><kbd>↵</kbd> select</span>
          <span><kbd>esc</kbd> close</span>
          <span><kbd>{shortcutLabel}</kbd> open anywhere</span>
        </p>
      </div>
    </div>
  </div>
}
