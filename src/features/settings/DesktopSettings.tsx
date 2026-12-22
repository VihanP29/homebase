import { useEffect } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Button, Card, ErrorNotice } from '../../components/ui'
import { isRevision, object, type CommandError } from '../../lib/contracts'
import { command } from '../../lib/native'
import { localReadOptions, localWriteOptions, settingsKey } from './query'

type MenuBarStatus = {
  keepRunningInMenuBar: boolean
  revision: number
  supported: boolean
  active: boolean
}

function isMenuBarStatus(value: unknown): value is MenuBarStatus {
  return object(value) && typeof value.keepRunningInMenuBar === 'boolean'
    && isRevision(value.revision) && typeof value.supported === 'boolean' && typeof value.active === 'boolean'
}

export const desktopKey = ['desktop-settings'] as const
const read = () => command('get_desktop_settings', undefined, isMenuBarStatus)
const save = (update: { keepRunningInMenuBar: boolean; expectedRevision: number }) =>
  command('update_desktop_settings', { update }, isMenuBarStatus)

export default function DesktopSettings({ settingsRevision }: { settingsRevision?: number }) {
  const client = useQueryClient()
  const { data, error, isFetching, refetch } = useQuery<MenuBarStatus, CommandError>({
    ...localReadOptions,
    queryKey: desktopKey,
    queryFn: read,
  })
  const mutation = useMutation<MenuBarStatus, CommandError, Parameters<typeof save>[0]>({
    ...localWriteOptions,
    mutationFn: save,
    onSuccess: status => client.setQueryData(desktopKey, status),
    onSettled: () => Promise.all([
      client.invalidateQueries({ queryKey: desktopKey }),
      client.invalidateQueries({ queryKey: settingsKey }),
    ]),
  })

  // Appearance, activity, and desktop behavior share the profile's settings
  // revision. Refresh this card when another Settings control saves.
  useEffect(() => {
    if (settingsRevision !== undefined && data && data.revision < settingsRevision) void refetch()
  }, [data, refetch, settingsRevision])

  if (data && !data.supported) return null
  const retry = () => { mutation.reset(); void refetch() }
  const failure = mutation.error ?? error

  return <Card className="desktop-settings">
    <fieldset disabled={!data || mutation.isPending || isFetching}>
      <legend>Menu bar</legend>
      {data && <>
        <label className="check-row">
          <span>Keep Homebase running in the menu bar</span>
          <input type="checkbox" checked={data.keepRunningInMenuBar} aria-describedby="menu-bar-help"
            onChange={event => mutation.mutate({ keepRunningInMenuBar: event.currentTarget.checked, expectedRevision: data.revision })} />
        </label>
        <p id="menu-bar-help" className="muted">When enabled, closing the main window hides it. Open Homebase or Quick Capture from the menu bar. Quit Homebase to end reminders and shortcuts.</p>
      </>}
    </fieldset>
    {!data && !error && <p className="muted" role="status">Loading menu bar settings…</p>}
    {mutation.isPending && <p className="muted" role="status">Saving menu bar preference…</p>}
    {failure && <ErrorNotice error={failure}>
      <Button onClick={retry} disabled={isFetching}>Reload settings</Button>
    </ErrorNotice>}
    {data?.keepRunningInMenuBar && !data.active && !mutation.isPending && <>
      <p className="warning-text" role="alert">The menu bar item is unavailable. Closing the main window will quit Homebase.</p>
      <Button onClick={retry} disabled={isFetching}>Retry menu bar item</Button>
    </>}
  </Card>
}
