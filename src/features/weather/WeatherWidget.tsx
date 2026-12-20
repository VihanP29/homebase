import { useMutation, useQuery } from '@tanstack/react-query'
import { Button, ErrorNotice } from '../../components/ui'
import type { CommandError } from '../../lib/contracts'
import { TitleField } from '../../widgets/common'
import { record, validTitle, type WidgetDefinition } from '../../widgets/registry'
import { localReadOptions, localWriteOptions } from '../settings/query'
import { weather, weatherKey, type WeatherView } from './client'
import './weather.css'

export const viewKey = [...weatherKey, 'forecast']
type Config = { title: string; hourly: boolean }

function conditions(code: number) {
  if (code < 4) return ['Clear', 'Mainly clear', 'Partly cloudy', 'Overcast'][code]
  if (code === 45 || code === 48) return 'Fog'
  if (code >= 95) return 'Thunderstorms'
  if (code >= 85 || (code >= 71 && code <= 77)) return 'Snow'
  if (code >= 80) return 'Showers'
  if ([56, 57, 66, 67].includes(code)) return 'Freezing rain'
  if (code >= 61) return 'Rain'
  if (code >= 51) return 'Drizzle'
  return 'Variable'
}
const degrees = (n: number) => Math.round(n) + '°'

export function Forecast({ data, hourly }: { data: WeatherView; hourly: boolean }) {
  const { settings, forecast, lastError } = data
  if (data.status !== 'ready') return <p>{data.status === 'disabled' ? 'Weather is off.' : 'Choose a location.'} <a href="#settings">Weather settings</a></p>
  const current = forecast?.current
  const metric = settings.units === 'metric'
  return <>
    <strong>{settings.placeName || [settings.latitude, settings.longitude].join(', ')}</strong>
    {lastError && <span className="warning-text" role="status">{lastError === 'offline' ? 'Offline' : 'Couldn’t update forecast'}{forecast && ' · Showing saved forecast'}</span>}
    {forecast && current && data.fetchedAt !== null ? <>
      <div className="weather-current">
        <strong>{degrees(current.temperature)}{metric ? 'C' : 'F'}</strong>
        <span>{conditions(current.code)}{current.apparentTemperature !== null && <small>Feels like {degrees(current.apparentTemperature)}</small>}</span>
      </div>
      <div className="small muted">
        {current.humidity !== null && <span>Humidity {current.humidity}% </span>}
        {current.windSpeed !== null && <span>Wind {Math.round(current.windSpeed)} {metric ? 'km/h' : 'mph'}</span>}
      </div>
      <div className="small">{data.freshness === 'stale' && <strong className="warning-text">Stale · </strong>}
        Updated {new Date(data.fetchedAt).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' })}
      </div>
      {hourly && forecast.hourly.length > 0 && <div className="weather-hours" tabIndex={0} aria-label="Hourly forecast in local time">
        {forecast.hourly.map((h, i) => <span key={i}><small>{h.time.slice(11)}</small><b>{degrees(h.temperature)}</b><small>{conditions(h.code)}</small></span>)}
      </div>}
      <div aria-label="Week ahead">{forecast.daily.map(d => <div key={d.date} className="weather-day">
        <span>{new Date(d.date + 'T12:00').toLocaleDateString(undefined, { weekday: 'short', day: 'numeric' })}</span>
        <span>{conditions(d.code)}{d.precipitationProbability !== null && ' · ' + d.precipitationProbability + '%'}</span>
        <span><span className="muted">{degrees(d.min)}</span> {degrees(d.max)}</span>
      </div>)}</div>
    </> : <p className="muted">No forecast saved yet.</p>}
  </>
}

function WeatherWidget({ config }: { config: Config }) {
  const query = useQuery<WeatherView, CommandError>({
    ...localReadOptions, queryKey: viewKey, queryFn: weather.read,
    refetchInterval: q => q.state.data?.status === 'ready' ? 60_000 : false,
  })
  const refresh = useMutation<boolean, CommandError>({
    ...localWriteOptions, mutationFn: weather.refresh, onSettled: () => { void query.refetch() },
  })
  if (!query.data) return query.error ? <ErrorNotice error={query.error}><Button onClick={() => void query.refetch()}>Retry</Button></ErrorNotice>
    : <p role="status">Loading weather…</p>
  return <div className="weather-widget">
    <Forecast data={query.data} hourly={config.hourly} />
    {query.data.status === 'ready' && <div className="form-actions">
      <Button onClick={() => refresh.mutate()} disabled={refresh.isPending}>{refresh.isPending ? 'Updating…' : 'Refresh'}</Button>
      {refresh.data === false && <small role="status">Try again in a minute.</small>}
    </div>}
    {(query.error || refresh.error) && <ErrorNotice error={(query.error || refresh.error)!} />}
    <small className="muted">{query.data.attribution.text}</small>
  </div>
}

export const weatherWidget: WidgetDefinition<Config> = {
  id: 'weather', title: 'Weather', category: 'personal', glyph: '☀', workspace: 'settings',
  description: 'Current conditions, today’s hours and the week ahead', version: 1, privacy: 'local',
  size: { minColumns: 3, defaultColumns: 4, maxColumns: 8, minRows: 5, defaultRows: 12, maxRows: 20 },
  defaultConfig: () => ({ title: 'Weather', hourly: true }),
  decode(version, value) {
    const c = record(value)
    if (version === 1 && c && Object.keys(c).length === 2 && validTitle(c.title) && typeof c.hourly === 'boolean')
      return { title: c.title, hourly: c.hourly }
  },
  View: WeatherWidget,
  Settings: ({ config, onChange }) => <>
    <TitleField value={config.title} onChange={title => onChange({ ...config, title })} />
    <label className="check-row">Show hourly forecast
    <input type="checkbox" checked={config.hourly} onChange={e => onChange({ ...config, hourly: e.target.checked })} />
  </label></>,
}
