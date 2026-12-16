import { QuickAdd } from '../features/tasks/TaskRow'
import { MoreLink, NumberField, TaskRows, TitleField, WithTasks } from './common'
import type { LimitConfig, WidgetSettingsProps, WidgetViewProps } from './registry'
import { todayProgress } from './taskViews'

export function ProgressRing({ done, total }: { done: number; total: number }) {
  const ratio = total === 0 ? 0 : done / total
  const radius = 34
  const circumference = 2 * Math.PI * radius
  const percent = Math.round(ratio * 100)
  return <figure className="w-ring" aria-label={`${done} of ${total} done today, ${percent} percent`}>
    <svg viewBox="0 0 84 84" width="84" height="84" aria-hidden="true">
      <circle cx="42" cy="42" r={radius} className="w-ring-track" />
      <circle cx="42" cy="42" r={radius} className="w-ring-value"
        strokeDasharray={circumference} strokeDashoffset={circumference * (1 - ratio)} />
    </svg>
    <figcaption aria-hidden="true"><strong>{percent}%</strong><span>{done} / {total}</span></figcaption>
  </figure>
}

/** Progress and list for tasks planned for or due today, plus overdue deadlines. */
export function TodayFocusWidget({ config }: WidgetViewProps<LimitConfig>) {
  return <WithTasks>{({ overview, lists, today }) => {
    const progress = todayProgress(overview.tasks, today)
    const shown = progress.tasks.slice(0, config.limit)
    const overdue = progress.overdue.slice(0, Math.max(0, config.limit - shown.length))
    return <>
      <div className="w-focus">
        <ProgressRing done={progress.done} total={progress.total} />
        <div className="w-focus-list">
          {progress.total === 0 ? <p className="muted">Nothing planned or due today. Add a task to plan your day.</p>
            : <TaskRows tasks={shown} lists={lists} today={today} label="Today" />}
          {overdue.length > 0 && <>
            <h3 className="section-label w-overdue-label">Overdue</h3>
            <TaskRows tasks={overdue} lists={lists} today={today} label="Overdue" />
          </>}
          <MoreLink hidden={progress.tasks.length + progress.overdue.length - shown.length - overdue.length} />
        </div>
      </div>
      <QuickAdd defaults={{ plannedDate: today }} label="Add to today" />
    </>
  }}</WithTasks>
}

export function LimitSettings({ config, onChange }: WidgetSettingsProps<LimitConfig>) {
  return <>
    <TitleField value={config.title} onChange={title => onChange({ ...config, title })} />
    <NumberField label="Tasks shown" value={config.limit} min={1} max={50} onChange={limit => onChange({ ...config, limit })} />
  </>
}
