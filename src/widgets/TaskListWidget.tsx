import { QuickAdd } from '../features/tasks/TaskRow'
import { useTasks } from '../features/tasks/query'
import { CheckField, MoreLink, NumberField, TaskRows, TitleField, WithTasks } from './common'
import type { TaskFilter, TaskListConfig, TaskScope, WidgetSettingsProps, WidgetViewProps } from './registry'
import { areasOf, taskListSelection } from './taskViews'

export const filterLabels: Record<TaskFilter, string> = {
  today: 'Today (planned or due)', upcoming: 'Upcoming', priority: 'Prioritized', open: 'All open', overdue: 'Overdue',
}

const emptyText: Record<TaskFilter, string> = {
  today: 'Nothing planned or due today.', upcoming: 'Nothing scheduled ahead.', priority: 'No prioritized open tasks.',
  open: 'No open tasks here.', overdue: 'Nothing overdue.',
}

/** Configurable task list over the shared task query (area/list scope and filter). */
export function TaskListWidget({ config }: WidgetViewProps<TaskListConfig>) {
  return <WithTasks>{({ overview, lists, today }) => {
    const { scope } = config
    const missing = scope.kind === 'list' ? !lists.has(scope.id)
      : scope.kind === 'area' && !overview.lists.some(list => list.areaId === scope.id)
    if (missing) return <p className="muted">The list or area this widget shows is no longer available. Configure it to choose another.</p>
    const all = taskListSelection(overview.tasks, lists, config, today)
    const shown = all.slice(0, config.limit)
    const defaults = {
      ...(config.scope.kind === 'list' ? { listId: config.scope.id } : {}),
      ...(config.filter === 'today' ? { plannedDate: today } : {}),
    }
    return <>
      {shown.length === 0 ? <p className="muted">{emptyText[config.filter]}</p>
        : <TaskRows tasks={shown} lists={lists} today={today} label={config.title} />}
      <MoreLink hidden={all.length - shown.length} />
      {config.filter !== 'overdue' && config.filter !== 'upcoming' && config.filter !== 'priority'
        && config.scope.kind !== 'area' && <QuickAdd defaults={defaults} label={`Add to ${config.title}`} />}
    </>
  }}</WithTasks>
}

const scopeValue = (scope: TaskScope) => scope.kind === 'all' ? 'all' : `${scope.kind}:${scope.id}`
function parseScope(value: string): TaskScope {
  const [kind, id] = value.split(':')
  return kind === 'area' || kind === 'list' ? { kind, id } : { kind: 'all' }
}

export function TaskListSettings({ config, onChange }: WidgetSettingsProps<TaskListConfig>) {
  const query = useTasks()
  const lists = query.data?.lists ?? []
  const current = scopeValue(config.scope)
  const known = current === 'all' || lists.some(list => `list:${list.id}` === current || `area:${list.areaId}` === current)
  return <>
    <TitleField value={config.title} onChange={title => onChange({ ...config, title })} />
    <label className="w-field">Show tasks from
      <select value={current} onChange={event => onChange({ ...config, scope: parseScope(event.target.value) })}>
        <option value="all">All areas and lists</option>
        {!known && <option value={current}>Unavailable list or area</option>}
        {areasOf(lists).map(area => <optgroup key={area.id} label={area.name}>
          <option value={`area:${area.id}`}>{area.name} (whole area)</option>
          {lists.filter(list => list.areaId === area.id).map(list => <option key={list.id} value={`list:${list.id}`}>{list.name}</option>)}
        </optgroup>)}
      </select>
      {query.error && <span className="w-field-error">Lists couldn’t load. You can still keep the current choice.</span>}
    </label>
    <label className="w-field">Filter
      <select value={config.filter} onChange={event => onChange({ ...config, filter: event.target.value as TaskFilter })}>
        {Object.entries(filterLabels).map(([value, label]) => <option key={value} value={value}>{label}</option>)}
      </select>
    </label>
    <NumberField label="Tasks shown" value={config.limit} min={1} max={50} onChange={limit => onChange({ ...config, limit })} />
    <CheckField label="Include completed tasks" checked={config.showCompleted} onChange={showCompleted => onChange({ ...config, showCompleted })} />
  </>
}
