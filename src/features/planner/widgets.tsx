import { Button, ErrorNotice } from '../../components/ui'
import { addDays } from '../../lib/time'
import { useTimeBlocks } from '../schedule/query'
import { useTasks, useToday } from '../tasks/query'
import { decodeLimitWidget, record, validTitle, type LimitConfig, type WidgetDefinition } from '../../widgets/registry'
import { FocusTimer } from './FocusTimer'
import { TodaysPlan } from './PlanCards'
import { usePlannerDay } from './query'
import { LimitSettings } from '../../widgets/TodayFocusWidget'
import './planner.css'

export type TitleConfig = { title: string }

/** `focus-timer` config, version 1: only a title. */
export function exactTitle(version: number, input: unknown): TitleConfig | undefined {
  const data = record(input)
  if (version !== 1 || !data || Object.keys(data).length !== 1 || !validTitle(data.title)) return
  return { title: data.title }
}

/** Home `focus-timer`: the same focus session record as the Planner. */
function FocusTimerWidget() {
  const today = useToday()
  const day = usePlannerDay(today)
  if (!day.data) return day.error
    ? <ErrorNotice error={day.error}><Button onClick={() => void day.refetch()}>Retry</Button></ErrorNotice>
    : <p role="status" className="muted">Loading focus timer…</p>
  return <div className="w-planner"><FocusTimer active={day.data.focus.active} /></div>
}

/** Home `todays-plan`: today's blocks and priorities from the shared queries. */
function TodaysPlanWidget({ config }: { config: LimitConfig }) {
  const today = useToday()
  const day = usePlannerDay(today)
  const blocks = useTimeBlocks(today, addDays(today, 1))
  const tasks = useTasks()
  const error = day.error ?? blocks.error
  if (!day.data || !blocks.data) return error
    ? <ErrorNotice error={error}><Button onClick={() => { void day.refetch(); void blocks.refetch() }}>Retry</Button></ErrorNotice>
    : <p role="status" className="muted">Loading today's plan…</p>
  return <div className="w-planner">
    <TodaysPlan blocks={blocks.data} priorities={day.data.plan.priorities} tasks={tasks.data} limit={config.limit} />
    <a className="small" href="#planner">Open Planner</a>
  </div>
}

export const focusTimerWidget: WidgetDefinition<TitleConfig> = {
  id: 'focus-timer', title: 'Focus timer', description: 'Start, pause and finish focus sessions',
  category: 'productivity', glyph: '◔', version: 1, privacy: 'local',
  size: { minColumns: 3, defaultColumns: 4, maxColumns: 8, minRows: 6, defaultRows: 8, maxRows: 12 },
  decode: exactTitle, defaultConfig: () => ({ title: 'Focus timer' }),
  View: FocusTimerWidget,
}

export const todaysPlanWidget: WidgetDefinition<LimitConfig> = {
  id: 'todays-plan', title: "Today's plan", description: "Checklist of today's blocks and priorities",
  category: 'productivity', glyph: '☷', version: 1, privacy: 'local',
  size: { minColumns: 3, defaultColumns: 4, maxColumns: 12, minRows: 5, defaultRows: 8, maxRows: 20 },
  decode: decodeLimitWidget, defaultConfig: () => ({ title: "Today's plan", limit: 8 }),
  View: TodaysPlanWidget, Settings: LimitSettings,
}
