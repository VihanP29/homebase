// Home widgets `habits-today` and `goals` (owner: Agent R, M5). Both read
// the same goal and habit records as the Goals page and check off through
// the same mutations. Streaks appear only for habits that opted in.
import { href } from '../../app/routes'
import { Button, ErrorNotice } from '../../components/ui'
import { CheckField, NumberField, TitleField } from '../../widgets/common'
import { intIn, record, validTitle, type WidgetDefinition, type WidgetSettingsProps } from '../../widgets/registry'
import { dailyTarget, frequencyText, goalSubtitle, habitsForToday, sortGoals, streakText } from './logic'
import { ProgressBar, TodayCheck } from './parts'
import { useGoals } from './query'
import './goals.css'

export type HabitsTodayConfig = { title: string; limit: number }
export type GoalsWidgetConfig = { title: string; limit: number; includePaused: boolean }

export function decodeHabitsToday(version: number, input: unknown): HabitsTodayConfig | undefined {
  const data = record(input)
  if (version !== 1 || !data || Object.keys(data).length !== 2 || !validTitle(data.title) || !intIn(data.limit, 1, 30)) return
  return { title: data.title, limit: data.limit }
}

export function decodeGoalsWidget(version: number, input: unknown): GoalsWidgetConfig | undefined {
  const data = record(input)
  if (version !== 1 || !data || Object.keys(data).length !== 3 || !validTitle(data.title)
      || !intIn(data.limit, 1, 20) || typeof data.includePaused !== 'boolean') return
  return { title: data.title, limit: data.limit, includePaused: data.includePaused }
}

function Loading({ what }: { what: string }) {
  const query = useGoals()
  return query.error
    ? <ErrorNotice error={query.error}><Button onClick={() => void query.refetch()}>Retry</Button></ErrorNotice>
    : <p role="status" className="muted">Loading {what}…</p>
}

export function HabitsTodayWidget({ config }: { config: HabitsTodayConfig }) {
  const query = useGoals()
  if (!query.data) return <Loading what="habits" />
  const habits = habitsForToday(query.data.habits)
  if (habits.length === 0) return <div className="w-goals">
    <p className="muted small">{query.data.habits.length === 0
      ? 'No habits yet. Add one to check it off here each day.'
      : 'Nothing asked of you today. Enjoy the rest day.'}</p>
    <a className="small" href={href('goals')}>Open Goals &amp; Habits</a>
  </div>
  return <div className="w-goals">
    <ul aria-label="Habits today">{habits.slice(0, config.limit).map(habit => {
      const streak = streakText(habit)
      const target = dailyTarget(habit)
      return <li key={habit.id}>
        <TodayCheck habit={habit} />
        <span>
          <a href={href('goals', `habit/${habit.id}`)}>{habit.name}</a>
          <span className="muted small">{frequencyText(habit)}
            {target > 1 && ` · ${habit.todayCount} of ${target}`}{streak && ` · ${streak}`}</span>
        </span>
      </li>
    })}</ul>
    {habits.length > config.limit && <a className="small" href={href('goals')}>{habits.length - config.limit} more</a>}
  </div>
}

export function GoalsWidget({ config }: { config: GoalsWidgetConfig }) {
  const query = useGoals()
  if (!query.data) return <Loading what="goals" />
  const goals = sortGoals(query.data.goals).filter(goal => goal.archivedAt === null
    && (goal.state === 'active' || (config.includePaused && goal.state === 'paused')))
  if (goals.length === 0) return <div className="w-goals">
    <p className="muted small">No active goals. Add one in Goals &amp; Habits when you’re ready.</p>
    <a className="small" href={href('goals')}>Open Goals &amp; Habits</a>
  </div>
  return <div className="w-goals">
    <ul aria-label="Goals">{goals.slice(0, config.limit).map(goal => <li key={goal.id} className="w-goal">
      <span>
        <a href={href('goals', goal.id)}>{goal.title}</a>
        <span className="muted small">{goalSubtitle(goal)}</span>
        <ProgressBar goal={goal} />
      </span>
    </li>)}</ul>
    {goals.length > config.limit && <a className="small" href={href('goals')}>{goals.length - config.limit} more</a>}
  </div>
}

function HabitsTodaySettings({ config, onChange }: WidgetSettingsProps<HabitsTodayConfig>) {
  return <>
    <TitleField value={config.title} onChange={title => onChange({ ...config, title })} />
    <NumberField label="Habits shown" value={config.limit} min={1} max={30} onChange={limit => onChange({ ...config, limit })} />
  </>
}

function GoalsSettings({ config, onChange }: WidgetSettingsProps<GoalsWidgetConfig>) {
  return <>
    <TitleField value={config.title} onChange={title => onChange({ ...config, title })} />
    <NumberField label="Goals shown" value={config.limit} min={1} max={20} onChange={limit => onChange({ ...config, limit })} />
    <CheckField label="Include paused goals" checked={config.includePaused}
      onChange={includePaused => onChange({ ...config, includePaused })} />
  </>
}

export const habitsTodayWidget: WidgetDefinition<HabitsTodayConfig> = {
  id: 'habits-today', title: 'Habits today', description: 'Check off today’s habits',
  category: 'personal', glyph: '✓', workspace: 'goals', version: 1, privacy: 'local',
  size: { minColumns: 3, defaultColumns: 4, maxColumns: 8, minRows: 4, defaultRows: 6, maxRows: 16 },
  decode: decodeHabitsToday, defaultConfig: () => ({ title: 'Habits today', limit: 6 }),
  View: HabitsTodayWidget, Settings: HabitsTodaySettings,
}

export const goalsWidget: WidgetDefinition<GoalsWidgetConfig> = {
  id: 'goals', title: 'Goals', description: 'Active goals and their progress',
  category: 'personal', glyph: '◉', workspace: 'goals', version: 1, privacy: 'local',
  size: { minColumns: 3, defaultColumns: 4, maxColumns: 8, minRows: 4, defaultRows: 6, maxRows: 16 },
  decode: decodeGoalsWidget, defaultConfig: () => ({ title: 'Goals', limit: 4, includePaused: false }),
  View: GoalsWidget, Settings: GoalsSettings,
}
