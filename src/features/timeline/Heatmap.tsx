// Owner: Agent P (M5). Daily-count calendar heatmap (last 26 weeks). Counts
// only; days with activity are buttons that open that day.
import { Button, ErrorNotice } from '../../components/ui'
import { cellLabel, formatCount, heatmapRange, heatmapWeeks } from './logic'
import { useHeatmap } from './query'

export function Heatmap({ today, timeZone, onPick }: { today: string; timeZone: string; onPick: (date: string) => void }) {
  const range = heatmapRange(today)
  const query = useHeatmap({ ...range, timeZone })
  if (!query.data) return query.error
    ? <ErrorNotice error={query.error}><Button onClick={() => void query.refetch()}>Retry</Button></ErrorNotice>
    : <p role="status" className="muted small">Loading activity…</p>
  const weeks = heatmapWeeks(query.data)
  const active = query.data.days.length
  return <div className="timeline-heatmap">
    <p className="muted small" id="timeline-heatmap-summary">
      {active === 0 ? 'No activity in the last 6 months.' : `${formatCount(active, 'active day')} in the last 6 months.`}</p>
    <div className="timeline-heatmap-grid" role="group" aria-describedby="timeline-heatmap-summary" aria-label="Activity by day">
      {weeks.map(week => <div key={week[0].date} className="timeline-heatmap-week">
        {week.map(cell => !cell.inRange
          ? <span key={cell.date} className="timeline-heat out" aria-hidden="true" />
          : cell.count === 0
            ? <span key={cell.date} className="timeline-heat level-0" title={cellLabel(cell)} aria-hidden="true" />
            : <button key={cell.date} type="button" className={`timeline-heat level-${cell.level}`} title={cellLabel(cell)}
              aria-label={cellLabel(cell)} onClick={() => onPick(cell.date)} />)}
      </div>)}
    </div>
    <p className="timeline-heatmap-legend muted small" aria-hidden="true">Less
      {[0, 1, 2, 3, 4].map(level => <span key={level} className={`timeline-heat level-${level}`} />)} More</p>
  </div>
}
