import { command } from '../../lib/native'
import {
  isDailyPlan, isDayOverview, isFocusResult, isReviewResult,
  type DailyPlan, type DayOverview, type DayQuery, type FocusChange, type FocusResult, type FocusStart, type PlanUpdate,
  type ReviewResult, type ReviewSubmit,
} from './contracts'

/** Planner commands (owner: Agent F). Time blocks go through `scheduleClient`. */
export const plannerClient = {
  day: (query: DayQuery) => command<DayOverview>('get_planner_day', { query }, isDayOverview),
  savePlan: (plan: PlanUpdate) => command<DailyPlan>('save_daily_plan', { plan }, isDailyPlan),
  startFocus: (start: FocusStart) => command<FocusResult>('start_focus_session', { start }, isFocusResult),
  changeFocus: (change: FocusChange) => command<FocusResult>('change_focus_session', { change }, isFocusResult),
  submitReview: (review: ReviewSubmit) => command<ReviewResult>('submit_daily_review', { review }, isReviewResult),
}
