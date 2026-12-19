// Owner: Agent R (M5). Typed native calls for goals and habits. Errors keep
// their `field` so a refused value gets a specific message.
import { invoke, isTauri } from '@tauri-apps/api/core'
import { captureError, type CaptureError } from '../capture/client'
import {
  isGoal, isGoalCreateResult, isGoalsOverview, isHabitHistory, isHabitResult,
  type ArchiveChange, type DayLog, type DayUnlog, type Goal, type GoalCreateResult, type GoalEdit, type GoalLinkChange,
  type GoalProgressChange, type GoalsOverview, type GoalStateChange, type HabitEdit, type HabitHistory, type HabitResult,
  type HistoryRequest, type NewGoal, type NewHabit, type PauseChange,
} from './contracts'

export type GoalsError = CaptureError

async function call<T>(name: string, args: Record<string, unknown> | undefined, valid: (value: unknown) => value is T): Promise<T> {
  if (!isTauri()) throw { code: 'unavailable', retryable: false } satisfies GoalsError
  let result: unknown
  try {
    result = await invoke<unknown>(name, args)
  } catch (error) {
    throw captureError(error)
  }
  if (!valid(result)) throw { code: 'unexpected', retryable: false } satisfies GoalsError
  return result
}

export const goalsClient = {
  overview: () => call<GoalsOverview>('get_goals', undefined, isGoalsOverview),
  createGoal: (goal: NewGoal) => call<GoalCreateResult>('create_goal', { goal }, isGoalCreateResult),
  editGoal: (edit: GoalEdit) => call<Goal>('edit_goal', { edit }, isGoal),
  setGoalState: (change: GoalStateChange) => call<Goal>('set_goal_state', { change }, isGoal),
  setGoalProgress: (change: GoalProgressChange) => call<Goal>('set_goal_progress', { change }, isGoal),
  archiveGoal: (change: ArchiveChange) => call<Goal>('archive_goal', { change }, isGoal),
  setGoalLink: (change: GoalLinkChange) => call<Goal>('set_goal_link', { change }, isGoal),
  createHabit: (habit: NewHabit) => call<HabitResult>('create_habit', { habit }, isHabitResult),
  editHabit: (edit: HabitEdit) => call<HabitResult>('edit_habit', { edit }, isHabitResult),
  setHabitPaused: (change: PauseChange) => call<HabitResult>('set_habit_paused', { change }, isHabitResult),
  archiveHabit: (change: ArchiveChange) => call<HabitResult>('archive_habit', { change }, isHabitResult),
  logDay: (log: DayLog) => call<HabitResult>('log_habit_day', { log }, isHabitResult),
  unlogDay: (unlog: DayUnlog) => call<HabitResult>('unlog_habit_day', { unlog }, isHabitResult),
  history: (request: HistoryRequest) => call<HabitHistory>('get_habit_history', { request }, isHabitHistory),
}
