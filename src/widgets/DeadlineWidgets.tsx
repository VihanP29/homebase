import { dateLabel } from '../features/tasks/views'
import { AddTask, CheckField, MoreLink, NumberField, TaskRows, TitleField, WithTasks } from './common'
import type { DeadlinesConfig, LimitConfig, WidgetSettingsProps, WidgetViewProps } from './registry'
import { addDays, deadlineSelection, prioritySelection } from './taskViews'

/** Open tasks with a priority, highest first, then by deadline. */
export function PriorityTasksWidget({ config }: WidgetViewProps<LimitConfig>) {
  return <WithTasks>{({ overview, lists, today }) => {
    const all = prioritySelection(overview.tasks)
    const shown = all.slice(0, config.limit)
    return <>
      {shown.length === 0 ? <p className="muted">No prioritized open tasks. Add one here or set a priority in Tasks.</p>
        : <TaskRows tasks={shown} lists={lists} today={today} label={config.title} />}
      <MoreLink hidden={all.length - shown.length} />
      <AddTask defaults={{ priority: 1 }} label="Add a high-priority task" />
    </>
  }}</WithTasks>
}

/**
 * Deadlines in the next N days, by actual due date only (never the planned
 * work date). Overdue deadlines are a separate, labeled group.
 */
export function DeadlinesWidget({ config }: WidgetViewProps<DeadlinesConfig>) {
  return <WithTasks>{({ overview, lists, today }) => {
    const { overdue, upcoming } = deadlineSelection(overview.tasks, today, config.days)
    const shownOverdue = config.includeOverdue ? overdue.slice(0, config.limit) : []
    const shown = upcoming.slice(0, Math.max(0, config.limit - shownOverdue.length))
    const hidden = (config.includeOverdue ? overdue.length : 0) + upcoming.length - shownOverdue.length - shown.length
    return <>
      {shownOverdue.length > 0 && <section className="w-overdue" aria-label="Overdue deadlines">
        <h3 className="section-label w-overdue-label">Overdue · {overdue.length}</h3>
        <TaskRows tasks={shownOverdue} lists={lists} today={today} label="Overdue deadlines" />
      </section>}
      {shown.length > 0 ? <section aria-label={`Due by ${dateLabel(addDays(today, config.days), today)}`}>
        {shownOverdue.length > 0 && <h3 className="section-label">Next {config.days} days</h3>}
        <TaskRows tasks={shown} lists={lists} today={today} label={`Deadlines in the next ${config.days} days`} />
      </section> : shownOverdue.length === 0 && <p className="muted">No deadlines in the next {config.days} days.</p>}
      <MoreLink hidden={hidden} />
      <AddTask defaults={{}} label="Add a task with a deadline" withDueDate={{ min: today }} />
    </>
  }}</WithTasks>
}

export function DeadlinesSettings({ config, onChange }: WidgetSettingsProps<DeadlinesConfig>) {
  return <>
    <TitleField value={config.title} onChange={title => onChange({ ...config, title })} />
    <NumberField label="Days ahead" value={config.days} min={1} max={90} onChange={days => onChange({ ...config, days })} />
    <NumberField label="Tasks shown" value={config.limit} min={1} max={50} onChange={limit => onChange({ ...config, limit })} />
    <CheckField label="Show overdue deadlines" checked={config.includeOverdue} onChange={includeOverdue => onChange({ ...config, includeOverdue })} />
  </>
}
