import { command } from '../../lib/native'
import {
  isFeedbackResult, isHiddenItems, isRecommendationSettings, isRediscovery, isResetResult, isSuggestions, isSuggestionSet,
  type EntityRef, type FeedbackInput, type FeedbackResult, type HiddenItem, type HistoryReset, type RecommendationSettings,
  type Rediscovery, type ResetResult, type SettingsUpdate, type Suggestion, type SuggestionSet, type SuggestQuery,
} from './contracts'

/** Recommendation commands (owner: Agent M). */
export const recommendClient = {
  suggest: (query: SuggestQuery) => command<SuggestionSet>('get_free_time_suggestions', { query }, isSuggestionSet),
  related: (entity: EntityRef, limit = 3) => command<Suggestion[]>('get_related_suggestions', { query: { entity, limit } }, isSuggestions),
  rediscovery: (all: boolean) => command<Rediscovery>('get_rediscovery', { query: { all } }, isRediscovery),
  feedback: (feedback: FeedbackInput) => command<FeedbackResult>('record_recommendation_feedback', { feedback }, isFeedbackResult),
  undo: (id: string) => command<FeedbackResult>('undo_recommendation_feedback', { undo: { id } }, isFeedbackResult),
  settings: () => command<RecommendationSettings>('get_recommendation_settings', undefined, isRecommendationSettings),
  updateSettings: (update: SettingsUpdate) => command<RecommendationSettings>('update_recommendation_settings', { update }, isRecommendationSettings),
  reset: (reset: HistoryReset) => command<ResetResult>('reset_recommendation_history', { reset }, isResetResult),
  hidden: () => command<HiddenItem[]>('get_hidden_recommendations', undefined, isHiddenItems),
  restore: (entity: EntityRef) => command<FeedbackResult>('restore_recommendation', { restore: { entity } }, isFeedbackResult),
}
