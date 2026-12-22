import { lazy, Suspense, useEffect, useRef, useState, type ReactNode, type RefObject } from 'react'
import { ErrorBoundary } from '../components/ui'
import HomePage from '../features/home/HomePage'
import { useOpenCaptureEvents } from '../features/capture/useOpenCapture'
import { ExternalCaptureReview } from '../features/capture/ExternalCaptureReview'
import CommandPalette from '../features/search/CommandPalette'
import { useSettings, useSettingsEvents } from '../features/settings/query'
import { useCalendarEvents } from '../features/calendar/query'
import { useScheduleEvents } from '../features/schedule/query'
import { usePlannerEvents } from '../features/planner/query'
import { useLearningEvents } from '../features/learning/query'
import { useProjectEvents } from '../features/projects/query'
import { useTaskEvents } from '../features/tasks/query'
import { useReminderEvents } from '../features/reminders/query'
import { useResourceEvents } from '../features/resources/query'
import { useExploreEvents } from '../features/explore/query'
import { useJournalEvents } from '../features/journal/query'
import { useGoalEvents } from '../features/goals/query'
import { useWeatherEvents } from '../features/weather/client'
import { useReviewEvents } from '../features/reviews/query'
import { useBoardEvents } from '../features/boards/query'
import { useLibraryEvents } from '../features/library/query'
import { useRecommendationEvents } from '../features/freetime/query'
import { useTimelineEvents } from '../features/timeline/query'
import { useFinanceEvents } from '../features/finance/query'
import { useShoppingEvents } from '../features/shopping/query'
import { useUtilityEvents } from '../features/utilities/query'
import { appEvents, routeLabel, useLocation, type RouteId } from './routes'
import { Sidebar } from './Sidebar'

// Workspaces load on first visit so Home starts with a smaller bundle.
const InboxPage = lazy(() => import('../features/inbox/InboxPage'))
const NotesPage = lazy(() => import('../features/notes/NotesPage'))
const SettingsPage = lazy(() => import('../features/settings/SettingsPage'))
const TasksPage = lazy(() => import('../features/tasks/TasksPage'))
const PlannerPage = lazy(() => import('../features/planner/PlannerPage'))
const CalendarPage = lazy(() => import('../features/calendar/CalendarPage'))
const ProjectsPage = lazy(() => import('../features/projects/ProjectsPage'))
const BoardsPage = lazy(() => import('../features/boards/BoardsPage'))
const LibraryPage = lazy(() => import('../features/resources/LibraryPage'))
const LearningPage = lazy(() => import('../features/learning/LearningPage'))
const ExplorePage = lazy(() => import('../features/explore/ExplorePage'))
const FreeTimePage = lazy(() => import('../features/freetime/FreeTimePage'))
const JournalPage = lazy(() => import('../features/journal/JournalPage'))
const TimelinePage = lazy(() => import('../features/timeline/TimelinePage'))
const WeeklyResetPage = lazy(() => import('../features/reviews/WeeklyResetPage'))
const GoalsPage = lazy(() => import('../features/goals/GoalsPage'))
const FinancesPage = lazy(() => import('../features/finance/FinancesPage'))
const ShoppingPage = lazy(() => import('../features/shopping/ShoppingPage'))
const Gallery = import.meta.env.DEV ? lazy(() => import('../dev/Gallery')) : null

function Workspace({ route }: { route: RouteId }) {
  switch (route) {
    case 'inbox': return <InboxPage />
    case 'tasks': return <TasksPage />
    case 'planner': return <PlannerPage />
    case 'calendar': return <CalendarPage />
    case 'projects': return <ProjectsPage />
    case 'boards': return <BoardsPage />
    case 'library': return <LibraryPage />
    case 'learning': return <LearningPage />
    case 'explore': return <ExplorePage />
    case 'free-time': return <FreeTimePage />
    case 'journal': return <JournalPage />
    case 'timeline': return <TimelinePage />
    case 'weekly-reset': return <WeeklyResetPage />
    case 'goals': return <GoalsPage />
    case 'finances': return <FinancesPage />
    case 'shopping': return <ShoppingPage />
    case 'notes': return <NotesPage />
    case 'settings': return <SettingsPage />
    case 'gallery': return Gallery
      ? <Suspense fallback={<p role="status">Opening gallery…</p>}><Gallery /></Suspense>
      : <HomePage />
    default: return <HomePage />
  }
}

// Mount inside Suspense so focus follows the workspace once its chunk is ready.
function WorkspaceArrival({ route, previous, main }: {
  route: RouteId
  previous: RefObject<RouteId>
  main: RefObject<HTMLElement | null>
}) {
  useEffect(() => {
    const workspace = main.current
    if (!workspace || route === previous.current) return
    previous.current = route
    workspace.scrollTop = 0
    const heading = workspace.querySelector<HTMLElement>('h1')
    if (heading) {
      heading.tabIndex = -1
      heading.focus({ preventScroll: true })
    } else {
      workspace.focus({ preventScroll: true })
    }
  }, [main, previous, route])
  return null
}

export default function App({ homePreview }: { homePreview?: ReactNode }) {
  const { route } = useLocation()
  const [sidebar, setSidebar] = useState(true)
  const main = useRef<HTMLElement>(null)
  const previousRoute = useRef(route)
  const { data } = useSettings()
  useSettingsEvents()
  useTaskEvents()
  useScheduleEvents()
  // M2 owners mount their change listeners here: calendar (E), planner (F), reminders (G).
  useReminderEvents()
  usePlannerEvents()
  useCalendarEvents()
  // M3 owners mount their change listeners here: projects (H), boards (I), resources (J).
  useProjectEvents()
  useResourceEvents()
  useBoardEvents()
  // M4 owners mount their change listeners here: learning (K), explore (L), recommendations (M); N reuses resources.
  useLibraryEvents()
  useRecommendationEvents()
  useExploreEvents()
  useLearningEvents()
  // M5 owners mount their change listeners here: journal (O), timeline (P), reviews (Q), goals (R).
  useTimelineEvents()
  useJournalEvents()
  useGoalEvents()
  useReviewEvents()
  // M6 owners mount their change listeners here: finance (S), shopping (T), weather (U), utilities (V).
  useWeatherEvents()
  useFinanceEvents()
  useShoppingEvents()
  useUtilityEvents()
  useOpenCaptureEvents()

  useEffect(() => {
    document.documentElement.dataset.theme = data?.theme ?? 'system'
  }, [data?.theme])

  useEffect(() => {
    document.title = `${routeLabel(route)} · Homebase`
  }, [route])

  return <div className={sidebar ? 'app-shell' : 'app-shell collapsed'}
    data-home-preview={homePreview != null && route === 'home' ? '' : undefined}>
    <button type="button" className="button skip-workspace"
      onClick={() => main.current?.focus({ preventScroll: true })}>Skip to workspace</button>
    <Sidebar route={route} showGallery={Gallery !== null && homePreview == null} onArrange={() => setSidebar(true)} />
    <div className="workspace">
      <header className="toolbar">
        <button type="button" className="button toggle-sidebar"
          aria-label={sidebar ? 'Collapse sidebar' : 'Expand sidebar'}
          aria-expanded={sidebar} aria-controls="sidebar"
          onClick={() => setSidebar(previous => !previous)}>☰</button>
        <span className="toolbar-workspace">{route === 'home' ? 'Homebase' : routeLabel(route)}</span>
        {homePreview != null && route === 'home' && <span className="prototype-label">Design preview</span>}
        <button type="button" className="button toolbar-search" aria-label="Search Homebase" aria-keyshortcuts="Meta+K"
          onClick={() => window.dispatchEvent(new CustomEvent(appEvents.openPalette))}>
          <span aria-hidden="true">⌕</span><span className="toolbar-search-label">Search Homebase…</span><kbd aria-hidden="true">⌘K</kbd>
        </button>
      </header>
      <main id="main" ref={main} tabIndex={-1} aria-label={routeLabel(route)}>
        <ErrorBoundary key={route} label="This workspace">
          <Suspense fallback={<p role="status" className="workspace-loading">Opening {routeLabel(route)}…</p>}>
            {route === 'home' && homePreview != null ? homePreview : <Workspace route={route} />}
            <WorkspaceArrival route={route} previous={previousRoute} main={main} />
          </Suspense>
        </ErrorBoundary>
      </main>
    </div>
    <CommandPalette />
    <ExternalCaptureReview />
  </div>
}
