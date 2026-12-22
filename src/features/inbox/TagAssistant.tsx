import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Button, Card, ErrorNotice } from '../../components/ui'
import type { CommandError } from '../../lib/contracts'
import { command } from '../../lib/native'
import type { InboxItem } from '../capture/contracts'
import { localReadOptions, localWriteOptions, settingsKey } from '../settings/query'

const assistantKey = [...settingsKey, 'tag-assistant']
const boolean = (value: unknown): value is boolean => typeof value === 'boolean'
const tags = (value: unknown): value is string[] => Array.isArray(value)
  && value.length <= 3 && value.every(tag => typeof tag === 'string' && /^[a-z-]{1,20}$/.test(tag))

function useAssistant() {
  return useQuery<boolean, CommandError>({
    ...localReadOptions, queryKey: assistantKey,
    queryFn: () => command('get_tag_assistant', undefined, boolean),
  })
}

export function TagAssistantSettings() {
  const query = useAssistant()
  const client = useQueryClient()
  const save = useMutation<boolean, CommandError, boolean>({
    ...localWriteOptions,
    mutationFn: enabled => command('set_tag_assistant', { enabled }, boolean),
    onSuccess: value => client.setQueryData(assistantKey, value),
    onSettled: () => client.invalidateQueries({ queryKey: assistantKey }),
  })
  return <Card>
    <h2>AI tag suggestions</h2>
    <p className="muted">Suggest tags for a capture when you ask. Requires Apple Intelligence on this Mac. Homebase uses the first 640 characters of the selected capture on this device.</p>
    {query.error ? <ErrorNotice error={query.error}><Button onClick={() => void query.refetch()}>Retry</Button></ErrorNotice>
      : query.isPending ? <p role="status">Loading AI preference…</p>
      : <label className="check-row"><span>Enable for this session</span>
        <input type="checkbox" disabled={save.isPending} checked={query.data ?? false}
          onChange={event => save.mutate(event.currentTarget.checked)} /></label>}
    {save.error && <ErrorNotice error={save.error} />}
  </Card>
}

export function CaptureTagAssistant({ item, onChoose }: { item: InboxItem; onChoose: (tag: string) => void }) {
  const status = useAssistant()
  // Unmount the result and its mutation when disabled or the capture changes.
  if (!status.data || item.privacy !== 'standard' || item.state !== 'inbox' || !item.text?.trim()) return null
  return <Suggestions key={item.id + ':' + item.revision} item={item} onChoose={onChoose} />
}

function Suggestions({ item, onChoose }: { item: InboxItem; onChoose: (tag: string) => void }) {
  const suggest = useMutation<string[], CommandError>({
    ...localWriteOptions,
    mutationFn: () => command('suggest_capture_tags', {
      request: { id: item.id, expectedRevision: item.revision },
    }, tags),
  })
  const available = suggest.data?.filter(tag => !item.tags.some(existing => existing.name.toLowerCase() === tag))
  return <div>
    <Button disabled={suggest.isPending} onClick={() => suggest.mutate()}>
      {suggest.isPending ? 'Suggesting…' : 'Suggest tags'}
    </Button>
    {suggest.error?.code === 'unavailable'
      ? <p role="status">Apple Intelligence couldn’t suggest tags. You can still add tags manually.</p>
      : suggest.error && <ErrorNotice error={suggest.error} />}
    {available && (available.length > 0
      ? <div className="form-actions" aria-label="Suggested tags">
        {available.map(tag => <Button key={tag} onClick={() => onChoose(tag)}>Use {tag}</Button>)}
      </div>
      : <p role="status">No new tags suggested.</p>)}
  </div>
}
