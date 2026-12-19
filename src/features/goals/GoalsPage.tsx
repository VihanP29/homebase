// Owner: Agent R (M5). Goals & Habits workspace (PROJECT_BRIEF §22, goals
// and habits mock): Goals and Habits tabs, + Add, the goal list with
// progress, a habits panel with this week's check-off, and inspectors at
// `#goals/<goalId>` and `#goals/habit/<habitId>`. No failure language;
// streaks appear only for habits that opted in.
import { useState } from 'react'
import { href, navigate, useLocation } from '../../app/routes'
import { Button, Card, ErrorNotice } from '../../components/ui'
import type { Goal, Habit } from './contracts'
import { AddGoal, AddHabit } from './forms'
import { GoalDetail } from './GoalDetail'
import { HabitDetail } from './HabitDetail'
import { categoryGlyphs, frequencyText, goalSubtitle, sortGoals, sortHabits, streakText, weekdayLetters, weekSummary } from './logic'
import { HabitWeek, ProgressBar } from './parts'
import { useGoals } from './query'
import './goals.css'

type Tab = 'goals' | 'habits'

export default function GoalsPage() {
  const query = useGoals()
  const { param } = useLocation()
  const habitParam = param?.startsWith('habit/') ? param.slice('habit/'.length) : null
  const goalParam = param && !habitParam ? param : null
  const [tab, setTab] = useState<Tab>(habitParam ? 'habits' : 'goals')
  const [adding, setAdding] = useState(false)
  const [showArchived, setShowArchived] = useState(false)
  const overview = query.data
  const goal = overview?.goals.find(entry => entry.id === goalParam)
  const habit = overview?.habits.find(entry => entry.id === habitParam)
  const missing = overview && param && !goal && !habit
  const goals = overview ? sortGoals(overview.goals).filter(entry => showArchived || entry.archivedAt === null) : []
  const habits = overview ? sortHabits(overview.habits).filter(entry => showArchived || entry.archivedAt === null) : []

  return <div className={`tasks-layout goals-layout${goal || habit ? ' with-inspector' : ''}`}>
    <div className="page-column wide">
      <header className="page-header goals-header">
        <h1 tabIndex={-1}><span className="goals-title-glyph" aria-hidden="true">◉</span> Goals &amp; Habits</h1>
        <Button className="primary" aria-expanded={adding} onClick={() => setAdding(value => !value)}>
          {adding ? 'Close' : '+ Add'}</Button>
      </header>
      <nav className="goals-tabs" aria-label="Goals and habits">
        {(['goals', 'habits'] as const).map(entry => <Button key={entry} aria-pressed={tab === entry}
          onClick={() => setTab(entry)}>{entry === 'goals' ? 'Goals' : 'Habits'}</Button>)}
        <label className="goals-check goals-archived-toggle">
          <input type="checkbox" checked={showArchived} onChange={event => setShowArchived(event.target.checked)} /> Show archived
        </label>
      </nav>
      {adding && <Card className="goals-add-card">
        {tab === 'goals'
          ? <AddGoal autoFocus onCreated={created => { setAdding(false); navigate('goals', created.id) }} />
          : <AddHabit autoFocus onCreated={id => { setAdding(false); navigate('goals', `habit/${id}`) }} />}
      </Card>}

      {!overview ? query.error
        ? <ErrorNotice error={query.error}><Button onClick={() => void query.refetch()}>Retry</Button></ErrorNotice>
        : <p role="status">Loading goals and habits…</p>
        : tab === 'goals'
          ? <div className="goals-columns">
            <GoalList goals={goals} selected={goalParam} onAdd={() => setAdding(true)} />
            <HabitsPanel habits={habits.filter(entry => entry.archivedAt === null)} selected={habitParam}
              onAdd={() => { setTab('habits'); setAdding(true) }} />
          </div>
          : <HabitList habits={habits} selected={habitParam} onAdd={() => setAdding(true)} />}
      {missing && <p className="notice" role="alert">That goal or habit no longer exists.</p>}
    </div>
    {goal && <GoalDetail key={goal.id} goal={goal} habits={overview?.habits ?? []} onClose={() => navigate('goals')} />}
    {habit && <HabitDetail key={habit.id} habit={habit} goals={overview?.goals ?? []} onClose={() => navigate('goals')} />}
  </div>
}

function GoalList({ goals, selected, onAdd }: { goals: Goal[]; selected: string | null; onAdd: () => void }) {
  return <Card className="goals-panel">
    <h2>Goals</h2>
    {goals.length === 0
      ? <div className="empty-state">
        <p className="muted">No goals yet. Write down something you’d like to grow toward, at your own pace.</p>
        <Button className="primary" onClick={onAdd}>Add a goal</Button>
      </div>
      : <ul className="goal-list" aria-label="Goals">{goals.map(goal => <li key={goal.id}
        className={`goal-row${goal.id === selected ? ' selected' : ''}${goal.state !== 'active' ? ' quiet' : ''}`}>
        <span className={`goal-glyph ${goal.category}`} aria-hidden="true">{categoryGlyphs[goal.category]}</span>
        <div className="goal-row-body">
          <a href={href('goals', goal.id)} aria-current={goal.id === selected ? 'true' : undefined}>{goal.title}</a>
          <span className="muted small">{goalSubtitle(goal)}{goal.archivedAt !== null && ' · Archived'}</span>
          <ProgressBar goal={goal} />
        </div>
        {goal.links.length > 0 && <span className="muted small goal-row-links" title="Linked items">
          {goal.links.length} linked</span>}
      </li>)}</ul>}
  </Card>
}

function WeekHeader() {
  return <ol className="habit-week habit-week-head" aria-hidden="true">
    {weekdayLetters.map((letter, index) => <li key={index}><span className="habit-week-letter">{letter}</span></li>)}
  </ol>
}

function HabitsPanel({ habits, selected, onAdd }: { habits: Habit[]; selected: string | null; onAdd: () => void }) {
  return <Card className="goals-panel habits-panel">
    <div className="habit-list-head"><h2>Habits <span className="muted small">This week</span></h2>
      {habits.length > 0 && <WeekHeader />}</div>
    {habits.length === 0
      ? <div className="empty-state">
        <p className="muted">No habits yet. Pick something small to come back to.</p>
        <Button onClick={onAdd}>Add a habit</Button>
      </div>
      : <ul className="habit-grid" aria-label="Habits this week">{habits.map(habit => <li key={habit.id}
        className={habit.id === selected ? 'selected' : ''}>
        <a href={href('goals', `habit/${habit.id}`)} className="habit-grid-name">{habit.name}
          {habit.state === 'paused' && <span className="muted small"> · paused</span>}</a>
        <HabitWeek habit={habit} />
      </li>)}</ul>}
  </Card>
}

function HabitList({ habits, selected, onAdd }: { habits: Habit[]; selected: string | null; onAdd: () => void }) {
  if (habits.length === 0) return <Card className="empty-state">
    <p className="muted">No habits yet. Habits can be daily, a number of times per week, or on chosen weekdays,
      and they can pause whenever life gets busy.</p>
    <Button className="primary" onClick={onAdd}>Add a habit</Button>
  </Card>
  return <Card className="goals-panel">
    <div className="habit-list-head"><h2>Habits</h2><WeekHeader /></div>
    <ul className="habit-list" aria-label="Habits">{habits.map(habit => {
      const streak = streakText(habit)
      return <li key={habit.id} className={`habit-row${habit.id === selected ? ' selected' : ''}`}>
        <div className="habit-row-body">
          <a href={href('goals', `habit/${habit.id}`)}>{habit.name}</a>
          <span className="muted small">{frequencyText(habit)} · {weekSummary(habit)}{streak && ` · ${streak}`}
            {habit.state === 'paused' && ' · Paused'}{habit.archivedAt !== null && ' · Archived'}</span>
        </div>
        <HabitWeek habit={habit} />
      </li>
    })}</ul>
  </Card>
}
