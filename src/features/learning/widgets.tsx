// Home widgets for learning (owner: Agent K, M4). Both read the same learning
// overview as the Learning workspace; starting a session here starts it there.
import { href } from '../../app/routes'
import { decodeLimitWidget, type LimitConfig, type WidgetDefinition, type WidgetSettingsProps } from '../../widgets/registry'
import { NumberField, TitleField } from '../../widgets/common'
import { Failed, StateChip } from './parts'
import { useLearning } from './query'
import { lastSessionLabel, stoppingPoint } from './rules'
import { SessionBar, StartSessionButton } from './SessionPanel'
import './learning.css'

function ItemsSettings({ config, onChange }: WidgetSettingsProps<LimitConfig>) {
  return <>
    <TitleField value={config.title} onChange={title => onChange({ ...config, title })} />
    <NumberField label="Topics shown" value={config.limit} min={1} max={20} onChange={limit => onChange({ ...config, limit })} />
  </>
}

function More({ hidden, view }: { hidden: number; view: string }) {
  return hidden > 0 ? <a className="small" href={href('learning', view)}>{hidden} more in Learning</a> : null
}

/** Home `learning-queue`: what you want to look into next, in queue order. */
export function LearningQueueWidget({ config }: { config: LimitConfig }) {
  const query = useLearning()
  if (!query.data) return query.error
    ? <Failed error={query.error} retry={() => void query.refetch()} />
    : <p role="status" className="muted">Loading queue…</p>
  const topics = new Map(query.data.topics.map(topic => [topic.id, topic]))
  const queue = query.data.queue
  if (queue.length === 0) return <div className="w-learning">
    <p className="muted">Your learning queue is empty.</p>
    <a className="small" href={href('learning')}>Browse topics</a>
  </div>
  return <div className="w-learning">
    <ol aria-label="Learning queue">{queue.slice(0, config.limit).map(id => {
      const topic = topics.get(id)!
      return <li key={id}>
        <span className="w-row"><a href={href('learning', id)}>{topic.title}</a><StateChip state={topic.state} /></span>
        {stoppingPoint(topic) && <span className="small muted">{stoppingPoint(topic)}</span>}
      </li>
    })}</ol>
    <More hidden={queue.length - config.limit} view="queue" />
  </div>
}

/** Home `continue-learning`: recent topics with their stopping point and Resume. */
export function ContinueLearningWidget({ config }: { config: LimitConfig }) {
  const query = useLearning()
  if (!query.data) return query.error
    ? <Failed error={query.error} retry={() => void query.refetch()} />
    : <p role="status" className="muted">Loading…</p>
  const { openSession, continueLearning } = query.data
  const topics = new Map(query.data.topics.map(topic => [topic.id, topic]))
  const now = Date.now()
  return <div className="w-learning">
    {openSession && <SessionBar session={openSession} />}
    {continueLearning.length === 0
      ? <p className="muted">Nothing in progress. Start a session from a topic and it appears here.</p>
      : <ul>{continueLearning.slice(0, config.limit).map(id => {
        const topic = topics.get(id)!
        return <li key={id}>
          <span className="w-row">
            <a href={href('learning', id)}>{topic.title}</a>
            <StartSessionButton topic={topic} openSession={openSession} resume={topic.latestSession !== null} className="" />
          </span>
          <span className="small muted">{stoppingPoint(topic) || lastSessionLabel(topic.lastSessionAt, now)}</span>
        </li>
      })}</ul>}
    <More hidden={continueLearning.length - config.limit} view="continue" />
  </div>
}

const size = { minColumns: 3, defaultColumns: 4, maxColumns: 12, minRows: 4, defaultRows: 7, maxRows: 20 }

export const learningQueueWidget: WidgetDefinition<LimitConfig> = {
  id: 'learning-queue', title: 'Learning queue', description: 'Topics you want to look into next',
  category: 'projects', glyph: '◎', workspace: 'learning', version: 1, privacy: 'local', size,
  decode: decodeLimitWidget, defaultConfig: () => ({ title: 'Learning queue', limit: 5 }),
  View: LearningQueueWidget, Settings: ItemsSettings,
}

export const continueLearningWidget: WidgetDefinition<LimitConfig> = {
  id: 'continue-learning', title: 'Continue learning', description: 'Pick up where you left off',
  category: 'projects', glyph: '▶', workspace: 'learning', version: 1, privacy: 'local', size,
  decode: decodeLimitWidget, defaultConfig: () => ({ title: 'Continue learning', limit: 3 }),
  View: ContinueLearningWidget, Settings: ItemsSettings,
}
