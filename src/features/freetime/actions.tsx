// Suggestion actions shared by Free-Time, Rediscover and the Home widget
// (owner: Agent M). Every action writes the same feedback log, so a hide or
// snooze anywhere applies on every surface and survives restarts.
import { useEffect, useRef, useState, type KeyboardEvent, type ReactNode } from 'react'
import { useQueryClient } from '@tanstack/react-query'
import { navigate } from '../../app/routes'
import { Button } from '../../components/ui'
import type { CommandError } from '../../lib/contracts'
import { projectClient } from '../projects/client'
import { projectsKey } from '../projects/query'
import { resourceClient } from '../resources/client'
import { resourcesKey } from '../resources/query'
import type { FeedbackKind, Suggestion, Surface } from './contracts'
import { refreshRecommendations, useFeedback, useUndoFeedback } from './query'
import { canArchive, entityRoute, feedbackStatus, snoozeChoices, undoable } from './rules'

type Status = { text: string; undoId: string | null }

/** `onDone` runs after any feedback that takes the item away. */
export function useSuggestionActions(surface: Surface, onDone?: () => void) {
  const client = useQueryClient()
  const feedback = useFeedback()
  const undo = useUndoFeedback()
  const [status, setStatus] = useState<Status | null>(null)
  const [archiveError, setArchiveError] = useState<CommandError | null>(null)
  const [archiving, setArchiving] = useState(false)

  function act(suggestion: Suggestion, kind: FeedbackKind, options: { snoozeDays?: number; then?: () => void } = {}) {
    const id = crypto.randomUUID()
    undo.reset()
    setArchiveError(null)
    feedback.mutate({ id, entity: suggestion.entity, kind, surface, snoozeDays: options.snoozeDays }, {
      onSuccess: () => {
        const text = feedbackStatus(kind, suggestion.title, options.snoozeDays)
        setStatus(text ? { text, undoId: undoable(kind) ? id : null } : null)
        if (kind !== 'started' && kind !== 'shown') onDone?.()
        options.then?.()
      },
    })
  }

  /** Opens the item where it lives and records that it was started. */
  function start(suggestion: Suggestion) {
    const [route, param] = entityRoute(suggestion.entity)
    act(suggestion, 'started', { then: () => navigate(route, param) })
  }

  /** Archive through the owner module (Library or Projects). */
  async function archive(suggestion: Suggestion) {
    if (!canArchive(suggestion.entity) || archiving) return
    setArchiving(true)
    setArchiveError(null)
    const change = { id: suggestion.entity.entityId, expectedRevision: suggestion.revision, archived: true }
    try {
      if (suggestion.entity.entityType === 'resource') await resourceClient.archive(change)
      else await projectClient.setArchived(change)
      setStatus({ text: `“${suggestion.title}” is archived.`, undoId: null })
    } catch (error) {
      setArchiveError(error as CommandError)
    } finally {
      setArchiving(false)
      void client.invalidateQueries({ queryKey: suggestion.entity.entityType === 'resource' ? resourcesKey : projectsKey })
      void refreshRecommendations(client)
    }
  }

  function revert() {
    if (!status?.undoId) return
    undo.mutate(status.undoId, { onSuccess: () => setStatus({ text: 'Undone.', undoId: null }) })
  }

  return {
    act, start, archive, revert, status,
    pending: feedback.isPending || archiving,
    error: feedback.error ?? undo.error ?? archiveError,
    clearStatus: () => setStatus(null),
  }
}

export type SuggestionActions = ReturnType<typeof useSuggestionActions>

export function ActionStatus({ actions }: { actions: SuggestionActions }) {
  const { status, error } = actions
  return <div className="ft-status">
    <span role="status">{status?.text ?? ''}</span>
    {status?.undoId && <Button className="ghost" onClick={actions.revert}>Undo</Button>}
    {error && <span role="alert" className="danger-text">
      {error.code === 'not_found' ? 'That item no longer exists.'
        : error.code === 'conflict' ? 'That item changed elsewhere. It has been refreshed.'
          : 'That didn’t save. Try again.'}
    </span>}
  </div>
}

/** A small disclosure menu: a button, then a list of choices. Escape closes. */
export function Menu({ label, buttonLabel, className = '', children }: {
  label: string; buttonLabel: string; className?: string
  children: (close: () => void) => ReactNode
}) {
  const [open, setOpen] = useState(false)
  const button = useRef<HTMLButtonElement>(null)
  const panel = useRef<HTMLDivElement>(null)
  useEffect(() => {
    if (open) panel.current?.querySelector<HTMLButtonElement>('button')?.focus()
  }, [open])
  const close = () => { setOpen(false); button.current?.focus() }
  const onKey = (event: KeyboardEvent) => {
    if (event.key === 'Escape') { event.stopPropagation(); close() }
  }
  return <span className={`ft-menu ${className}`} onKeyDown={onKey}>
    <button type="button" ref={button} className="button" aria-expanded={open} aria-label={label}
      onClick={() => setOpen(value => !value)}>{buttonLabel}</button>
    {open && <div ref={panel} className="ft-menu-panel" role="group" aria-label={label}
      onBlur={event => { if (!event.currentTarget.parentElement?.contains(event.relatedTarget as Node | null)) setOpen(false) }}>
      {children(close)}
    </div>}
  </span>
}

export function SnoozeMenu({ suggestion, actions }: { suggestion: Suggestion; actions: SuggestionActions }) {
  return <Menu label={`Snooze ${suggestion.title}`} buttonLabel="Snooze">
    {close => snoozeChoices.map(choice => <Button key={choice.days} disabled={actions.pending}
      onClick={() => { actions.act(suggestion, 'snoozed', { snoozeDays: choice.days }); close() }}>{choice.label}</Button>)}
  </Menu>
}

export function MoreMenu({ suggestion, actions, experienced = false }: {
  suggestion: Suggestion; actions: SuggestionActions; experienced?: boolean
}) {
  return <Menu label={`More actions for ${suggestion.title}`} buttonLabel="⋯" className="ft-more">
    {close => <>
      {experienced && <Button disabled={actions.pending} onClick={() => { actions.act(suggestion, 'experienced'); close() }}>
        Mark as experienced</Button>}
      <Button disabled={actions.pending} onClick={() => { actions.act(suggestion, 'no_longer_relevant'); close() }}>
        No longer relevant</Button>
      {canArchive(suggestion.entity) && <Button disabled={actions.pending} onClick={() => { void actions.archive(suggestion); close() }}>
        Archive {suggestion.entity.entityType === 'project' ? 'project' : 'in Library'}</Button>}
    </>}
  </Menu>
}
