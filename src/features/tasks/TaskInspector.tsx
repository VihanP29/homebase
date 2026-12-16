import { useEffect, useState, type FormEvent } from 'react'
import { Button, ErrorNotice } from '../../components/ui'
import { isLocalDate, type Priority, type Task, type TaskList } from '../../lib/contracts'
import { useArchiveTask, useEditTask } from './query'

const fields = (task: Task) => ({
  title: task.title, notes: task.notes, listId: task.listId,
  priority: task.priority ?? 0, dueDate: task.dueDate ?? '', plannedDate: task.plannedDate ?? '',
})
const same = (a: ReturnType<typeof fields>, b: ReturnType<typeof fields>) =>
  (Object.keys(a) as (keyof typeof a)[]).every(key => a[key] === b[key])

export function TaskInspector({ task, lists, onClose }: { task: Task; lists: TaskList[]; onClose: () => void }) {
  const [draft, setDraft] = useState(() => fields(task))
  const [base, setBase] = useState(() => ({ revision: task.revision, fields: fields(task) }))
  // Completion elsewhere bumps the revision without touching these fields:
  // rebase silently. A real edit elsewhere keeps the base so saving reports a conflict.
  useEffect(() => {
    if (task.revision !== base.revision && same(fields(task), base.fields)) setBase(current => ({ ...current, revision: task.revision }))
  }, [task, base])
  const reload = () => { setDraft(fields(task)); setBase({ revision: task.revision, fields: fields(task) }); edit.reset() }
  const edit = useEditTask()
  const archive = useArchiveTask()
  const stale = edit.error?.code === 'conflict' || archive.error?.code === 'conflict'
  const invalid = !draft.title.trim() || (draft.dueDate !== '' && !isLocalDate(draft.dueDate))
    || (draft.plannedDate !== '' && !isLocalDate(draft.plannedDate))
  const set = (patch: Partial<typeof draft>) => { setDraft(current => ({ ...current, ...patch })); edit.reset() }

  const save = (event: FormEvent) => {
    event.preventDefault()
    if (invalid) return
    edit.mutate({
      id: task.id, expectedRevision: base.revision, listId: draft.listId,
      title: draft.title.trim(), notes: draft.notes,
      priority: draft.priority === 0 ? null : draft.priority as Priority,
      dueDate: draft.dueDate || null, plannedDate: draft.plannedDate || null,
    }, { onSuccess: saved => setBase({ revision: saved.revision, fields: fields(saved) }) })
  }

  return <aside className="inspector card" aria-label="Task details">
    <div className="widget-header">
      <h2>Task details</h2>
      <Button aria-label="Close task details" onClick={onClose}>Close</Button>
    </div>
    <form className="inspector-form" onSubmit={save}>
      <label>Title<input value={draft.title} maxLength={500} required onChange={e => set({ title: e.target.value })} /></label>
      <label>List<select value={draft.listId} onChange={e => set({ listId: e.target.value })}>
        {lists.map(list => <option key={list.id} value={list.id}>{list.areaName} · {list.name}</option>)}
      </select></label>
      <label>Priority<select value={draft.priority} onChange={e => set({ priority: Number(e.target.value) })}>
        <option value={0}>None</option><option value={1}>High</option><option value={2}>Medium</option><option value={3}>Low</option>
      </select></label>
      <div className="date-pair">
        <label>Planned for<input type="date" value={draft.plannedDate} onChange={e => set({ plannedDate: e.target.value })} /></label>
        <label>Deadline<input type="date" value={draft.dueDate} onChange={e => set({ dueDate: e.target.value })} /></label>
      </div>
      <p className="muted small">The planned date is when you intend to work on it. Changing it never moves the deadline.</p>
      <label>Notes<textarea rows={5} value={draft.notes} maxLength={20000} onChange={e => set({ notes: e.target.value })} /></label>
      <div className="form-actions">
        <Button type="submit" className="primary" disabled={invalid || edit.isPending}>{edit.isPending ? 'Saving…' : 'Save'}</Button>
        {edit.isSuccess && <span className="muted" role="status">Saved</span>}
        <Button disabled={archive.isPending} onClick={() => archive.mutate(
          { id: task.id, expectedRevision: base.revision }, { onSuccess: onClose })}>Archive</Button>
      </div>
      {(edit.error || archive.error) && <ErrorNotice error={(edit.error ?? archive.error)!}>
        {stale && <><p className="muted">This task changed elsewhere. Your edits are still here.</p>
          <Button onClick={reload}>Discard my edits and load latest</Button></>}
      </ErrorNotice>}
    </form>
  </aside>
}
