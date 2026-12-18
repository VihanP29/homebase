// Owner: Agent L (M4). Quick add: a title, a category and an optional link
// (optionally kept in the Library too). Every other property is optional and
// edited in the item detail. Client ids are kept until success, so a retry
// after a lost reply never creates a second item or resource.
import { useRef, useState, type FormEvent } from 'react'
import { Button } from '../../components/ui'
import { categories, exploreLimits, type Category, type CreateResult } from './contracts'
import { categoryLabels, exploreMessage, looksLikeUrl } from './logic'
import { useCreateExplore } from './query'

export function createdMessage(result: CreateResult): string {
  const title = `“${result.item.title}”`
  if (!result.created) return `${title} is already in Explore.`
  return result.libraryDuplicate
    ? `Saved ${title}. The link was already in your Library, so that resource is used.`
    : `Saved ${title} to Explore.`
}

export function QuickAdd({ defaultCategory = 'try', onCreated, autoFocus = false }: {
  defaultCategory?: Category
  onCreated?: (result: CreateResult) => void
  autoFocus?: boolean
}) {
  const create = useCreateExplore()
  const [title, setTitle] = useState('')
  const [category, setCategory] = useState<Category>(defaultCategory)
  const [url, setUrl] = useState('')
  const [library, setLibrary] = useState(false)
  const [problem, setProblem] = useState<string>()
  const [result, setResult] = useState<CreateResult>()
  const [formId] = useState(() => crypto.randomUUID())
  // One pair of ids per attempted content; changed content gets new ids.
  const attempt = useRef<{ key: string; item: string; resource: string } | null>(null)

  const submit = (event: FormEvent) => {
    event.preventDefault()
    if (create.isPending) return
    setResult(undefined)
    const link = url.trim()
    if (!title.trim()) { setProblem('Give it a title.'); return }
    if (link && !looksLikeUrl(link)) { setProblem('Enter a full web address starting with http:// or https://.'); return }
    setProblem(undefined)
    const key = JSON.stringify([title.trim(), category, link, library])
    if (attempt.current?.key !== key) attempt.current = { key, item: crypto.randomUUID(), resource: crypto.randomUUID() }
    const ids = attempt.current
    create.mutate({
      id: ids.item, title: title.trim(), category,
      ...(link ? { url: link } : {}),
      ...(link && library ? { libraryResourceId: ids.resource } : {}),
    }, {
      onSuccess: done => {
        attempt.current = null
        setResult(done)
        setTitle('')
        setUrl('')
        onCreated?.(done)
      },
    })
  }

  return <form className="explore-add" onSubmit={submit} aria-label="Add to Explore">
    <div className="explore-add-row">
      <label className="explore-hidden-label" htmlFor={`${formId}-title`}>Title</label>
      <input id={`${formId}-title`} placeholder="Something to watch, read, visit or try…" value={title}
        maxLength={exploreLimits.titleChars} autoFocus={autoFocus} aria-invalid={problem && !title.trim() ? true : undefined}
        onChange={event => setTitle(event.target.value)} />
      <label className="explore-hidden-label" htmlFor={`${formId}-category`}>Category</label>
      <select id={`${formId}-category`} value={category} onChange={event => setCategory(event.target.value as Category)}>
        {categories.map(entry => <option key={entry} value={entry}>{categoryLabels[entry]}</option>)}
      </select>
    </div>
    <div className="explore-add-row">
      <label className="explore-hidden-label" htmlFor={`${formId}-url`}>Link (optional)</label>
      <input id={`${formId}-url`} type="url" inputMode="url" placeholder="Link (optional)" value={url}
        maxLength={exploreLimits.urlChars} onChange={event => setUrl(event.target.value)} />
      <label className="explore-check">
        <input type="checkbox" checked={library} disabled={!url.trim()} onChange={event => setLibrary(event.target.checked)} />
        Also keep in Library
      </label>
      <Button type="submit" className="primary" disabled={create.isPending || !title.trim()}>
        {create.isPending ? 'Saving…' : 'Save'}</Button>
    </div>
    {problem && <p className="field-error" role="alert">{problem}</p>}
    {!problem && create.error && <p className="field-error" role="alert">{exploreMessage(create.error)}</p>}
    {result && !create.isPending && <p className="muted small" role="status">{createdMessage(result)}</p>}
    <p className="muted small explore-note">No dates or reminders: Explore is for whenever you feel like it.</p>
  </form>
}
