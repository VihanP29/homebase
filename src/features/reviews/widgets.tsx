// Home widget `weekly-objectives` (owner: Agent Q, M5): the priorities chosen
// in the latest completed Weekly Reset, checked off from Home. Reads the
// same review rows as the Weekly Reset page; never shows the reflection.
import { href } from '../../app/routes'
import { Button } from '../../components/ui'
import { CheckField, TitleField } from '../../widgets/common'
import { record, validTitle, type WidgetDefinition, type WidgetSettingsProps } from '../../widgets/registry'
import { isDone, reviewMessage, shortDate, targetLabels } from './logic'
import { useObjectives, usePriorityDone } from './query'
import './reviews.css'

export type ObjectivesConfig = { title: string; showDone: boolean }

export function decodeObjectives(version: number, input: unknown): ObjectivesConfig | undefined {
  const data = record(input)
  if (version !== 1 || !data || Object.keys(data).length !== 2 || !validTitle(data.title)
      || typeof data.showDone !== 'boolean') return
  return { title: data.title, showDone: data.showDone }
}

export function WeeklyObjectivesWidget({ config }: { config: ObjectivesConfig }) {
  const query = useObjectives()
  const done = usePriorityDone()
  if (!query.data) return query.error
    ? <div className="notice"><p role="alert">{reviewMessage(query.error)}</p>
      <Button onClick={() => void query.refetch()}>Retry</Button></div>
    : <p role="status" className="muted">Loading weekly objectives…</p>
  const data = query.data
  const startLabel = data.thisWeekState === 'draft' ? 'Resume this week’s reset'
    : data.thisWeekState === 'completed' ? 'Open this week’s reset' : 'Start Weekly Reset'
  const link = <a className="small" href={href('weekly-reset', data.thisWeekReviewId)}>{startLabel}</a>
  if (data.reviewId === null || data.priorities.length === 0) return <div className="w-objectives">
    <p className="muted small">{data.reviewId === null
      ? 'No priorities yet. Choose them at the end of a Weekly Reset.'
      : 'The last Weekly Reset chose no priorities.'}</p>
    {link}
  </div>
  const shown = config.showDone ? data.priorities : data.priorities.filter(priority => !isDone(priority))
  const remaining = data.priorities.filter(priority => !isDone(priority)).length
  return <div className="w-objectives">
    <p className="muted small">From the week of {shortDate(data.reviewWeekStart!)} · {remaining} of {data.priorities.length} open</p>
    {shown.length === 0
      ? <p className="small">Every priority is done.</p>
      : <ul aria-label="Weekly objectives">{shown.map(priority => <li key={priority.id} className={isDone(priority) ? 'done' : ''}>
        <input type="checkbox" aria-label={`${priority.title} done`} checked={isDone(priority)}
          disabled={done.isPending || (priority.targetDone && priority.doneAt === null)}
          onChange={event => done.mutate({ id: priority.id, expectedRevision: priority.revision, done: event.target.checked })} />
        <span>{priority.title}</span>
        <span className="muted small">{targetLabels[priority.targetType]}</span>
      </li>)}</ul>}
    {done.error && <p className="small" role="alert">{reviewMessage(done.error)}</p>}
    {link}
  </div>
}

function ObjectivesSettings({ config, onChange }: WidgetSettingsProps<ObjectivesConfig>) {
  return <>
    <TitleField value={config.title} onChange={title => onChange({ ...config, title })} />
    <CheckField label="Show done priorities" checked={config.showDone} onChange={showDone => onChange({ ...config, showDone })} />
  </>
}

export const weeklyObjectivesWidget: WidgetDefinition<ObjectivesConfig> = {
  id: 'weekly-objectives', title: 'Weekly objectives', description: 'Priorities chosen in your last Weekly Reset',
  category: 'productivity', glyph: '↻', workspace: 'weekly-reset', version: 1, privacy: 'local',
  size: { minColumns: 3, defaultColumns: 4, maxColumns: 8, minRows: 4, defaultRows: 6, maxRows: 14 },
  decode: decodeObjectives, defaultConfig: () => ({ title: 'Weekly objectives', showDone: true }),
  View: WeeklyObjectivesWidget, Settings: ObjectivesSettings,
}
