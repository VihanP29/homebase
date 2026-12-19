// Owner: Agent R (M5). Shared goal and habit pieces: progress bar, the
// habit week row with check-off buttons, and the heatmap calendar. Used by
// the Goals page and the Home widgets over the same cached records.
import { href } from '../../app/routes'
import type { DayCell, Goal, Habit } from './contracts'
import {
  canLog, dailyTarget, dayLabel, heatColumns, nextCount, progressText, statusLabels, weekdayLetters,
} from './logic'
import { useLogDay, useUnlogDay } from './query'

export function ProgressBar({ goal }: { goal: Goal }) {
  const percent = goal.progress.percent
  return <div className="goal-progress">
    {percent !== null && <div className="goal-progress-track" role="progressbar" aria-label={`${goal.title} progress`}
      aria-valuemin={0} aria-valuemax={100} aria-valuenow={percent}>
      <span style={{ width: `${percent}%` }} />
    </div>}
    <span className="muted small">{progressText(goal)}</span>
  </div>
}

const marks: Record<DayCell['status'], string> = {
  done: '✓', partial: '◐', open: '', rest: '·', paused: '‖', before: '', future: '',
}

/** One habit's Monday–Sunday cells. Today and earlier days toggle a log. */
export function HabitWeek({ habit, onError }: { habit: Habit; onError?: (error: unknown) => void }) {
  const log = useLogDay()
  const unlog = useUnlogDay()
  const target = dailyTarget(habit)
  const busy = log.isPending || unlog.isPending
  const toggle = (cell: DayCell) => {
    const next = nextCount(habit, cell.count)
    const options = { onError }
    if (next === null) unlog.mutate({ habitId: habit.id, localDate: cell.date }, options)
    else log.mutate({ habitId: habit.id, localDate: cell.date, count: next }, options)
  }
  return <ol className="habit-week" aria-label={`${habit.name} this week`}>
    {habit.week.map((cell, index) => {
      const disabled = !canLog(habit) || cell.status === 'future' || busy
      const label = `${habit.name}, ${dayLabel(cell, target)}`
      return <li key={cell.date}>
        <span className="habit-week-letter" aria-hidden="true">{weekdayLetters[index]}</span>
        <button type="button" className={`habit-cell ${cell.status}${cell.date === habit.today ? ' today' : ''}`}
          aria-label={label} title={statusLabels[cell.status]} aria-pressed={cell.status === 'done'}
          disabled={disabled} onClick={() => toggle(cell)}>
          <span aria-hidden="true">{marks[cell.status]}</span>
        </button>
      </li>
    })}
  </ol>
}

/** Today's check-off as one button (widget and list rows). */
export function TodayCheck({ habit }: { habit: Habit }) {
  const log = useLogDay()
  const unlog = useUnlogDay()
  const target = dailyTarget(habit)
  const done = habit.todayCount >= target
  const next = nextCount(habit, habit.todayCount)
  const label = done ? `Undo today for ${habit.name}`
    : target > 1 ? `Log ${habit.name} (${habit.todayCount} of ${target} today)` : `Mark ${habit.name} done today`
  return <button type="button" className={`habit-check${done ? ' done' : habit.todayCount > 0 ? ' partial' : ''}`}
    aria-label={label} aria-pressed={done} disabled={!canLog(habit) || log.isPending || unlog.isPending}
    onClick={() => next === null
      ? unlog.mutate({ habitId: habit.id, localDate: habit.today })
      : log.mutate({ habitId: habit.id, localDate: habit.today, count: next })}>
    <span aria-hidden="true">{done ? '✓' : target > 1 && habit.todayCount > 0 ? habit.todayCount : ''}</span>
  </button>
}

/** Calendar heatmap: one column per week, Monday at the top. */
export function Heatmap({ days, target, label }: { days: DayCell[]; target: number; label: string }) {
  const columns = heatColumns(days, target)
  return <div className="habit-heatmap" role="group" aria-label={label}>
    <ol className="habit-heatmap-days" aria-hidden="true">
      {weekdayLetters.map((letter, index) => <li key={index}>{index % 2 === 0 ? letter : ''}</li>)}
    </ol>
    <ol className="habit-heatmap-grid">
      {columns.map(column => <li key={column[0].date}>
        <ol>{column.map(cell => <li key={cell.date} className={`heat ${cell.status} level-${cell.level}`}
          title={dayLabel(cell, target)}><span className="goals-hidden-label">{dayLabel(cell, target)}</span></li>)}</ol>
      </li>)}
    </ol>
    <p className="habit-heatmap-legend muted small" aria-hidden="true">
      <span className="heat level-0" /> No log <span className="heat level-4" /> Done <span className="heat paused" /> Paused
    </p>
  </div>
}

export const linkHref = (type: Goal['links'][number]['targetType'], id: string) => {
  switch (type) {
    case 'project': return href('projects', id)
    case 'task': return href('tasks', id)
    case 'milestone': return href('projects', `milestone/${id}`)
    case 'habit': return href('goals', `habit/${id}`)
  }
}
