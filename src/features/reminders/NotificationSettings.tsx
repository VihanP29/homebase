// Owner: Agent G. Settings → Notifications card. The preference lives in
// `reminder_preferences`; notifications are sent from Rust only (ADR-035).
import { useState } from 'react'
import { Button, Card, ErrorNotice } from '../../components/ui'
import { reminderClient } from './client'
import { useNotificationPreferences, useRemindersMutation } from './query'
import { RemindersPanel } from './ReminderControls'

export default function NotificationSettings() {
  const query = useNotificationPreferences()
  const update = useRemindersMutation(reminderClient.updatePreferences)
  const test = useRemindersMutation(reminderClient.testNotification)
  const [status, setStatus] = useState('')
  const [showAll, setShowAll] = useState(false)
  return <Card>
    <fieldset disabled={update.isPending}>
      <legend>Notifications</legend>
      <p className="muted">Reminders appear as macOS notifications <strong>only while Homebase is running</strong>.
        After you quit, nothing fires; reminders that came due while Homebase was closed are shown as missed the next time you open it,
        with one summary notification.</p>
      {query.data ? <label className="check-row">
        <span>Show reminder notifications</span>
        <input type="checkbox" checked={query.data.notificationsEnabled} onChange={event => {
          const enabled = event.currentTarget.checked
          setStatus('')
          update.mutate({ notificationsEnabled: enabled, expectedRevision: query.data.revision }, {
            onSuccess: saved => setStatus(saved.notificationsEnabled ? 'Reminder notifications are on.' : 'Reminder notifications are off. Due reminders still appear in Homebase.'),
          })
        }} />
      </label> : query.error
        ? <ErrorNotice error={query.error}><Button onClick={() => void query.refetch()}>Retry</Button></ErrorNotice>
        : <p className="muted" role="status">Loading notification settings…</p>}
      <p className="muted small">If no notification appears, allow notifications for Homebase in System Settings → Notifications.</p>
      <div className="form-actions">
        <Button disabled={test.isPending} onClick={() => { setStatus(''); test.mutate(undefined, { onSuccess: () => setStatus('Test notification sent.') }) }}>
          {test.isPending ? 'Sending…' : 'Send test notification'}</Button>
        <Button aria-expanded={showAll} onClick={() => setShowAll(open => !open)}>{showAll ? 'Hide reminders' : 'Show all reminders'}</Button>
        <span className="muted" role="status">{status}</span>
      </div>
      {(update.error ?? test.error) && <ErrorNotice error={(update.error ?? test.error)!}>
        {update.error?.code === 'conflict' && <Button onClick={() => { update.reset(); void query.refetch() }}>Load saved setting</Button>}
      </ErrorNotice>}
    </fieldset>
    {showAll && <RemindersPanel />}
  </Card>
}
