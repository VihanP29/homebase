import { useState } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import type { CommandError } from '../../lib/contracts'
import { Button, Card, ErrorNotice } from '../../components/ui'
import { localReadOptions, localWriteOptions } from '../settings/query'
import { weather, weatherKey, type Results, type Settings } from './client'
import './weather.css'

const settingsKey = [...weatherKey, 'settings']

function Location({ saved, save, pending }: { saved: Settings; save: (s: Settings) => void; pending: boolean }) {
  const [query, setQuery] = useState('')
  const [name, setName] = useState(saved.placeName ?? '')
  const [lat, setLat] = useState(String(saved.latitude ?? ''))
  const [lon, setLon] = useState(String(saved.longitude ?? ''))
  const [units, setUnits] = useState(saved.units)
  const search = useMutation<Results, CommandError, string>({ ...localWriteOptions, mutationFn: weather.search })
  return <fieldset disabled={pending} className="weather-location">
    <form className="form-actions" onSubmit={e => { e.preventDefault(); search.mutate(query.trim()) }}>
      <label>City or place<input required minLength={2} maxLength={100} value={query} disabled={search.isPending}
        onChange={e => { setQuery(e.target.value); search.reset() }} /></label>
      <Button type="submit" disabled={search.isPending || query.trim().length < 2}>{search.isPending ? 'Searching…' : 'Search'}</Button>
    </form>
    {search.error && <ErrorNotice error={search.error} />}
    {search.data && (search.data.error ? <p role="alert">Search unavailable. Try again or enter coordinates.</p>
      : search.data.places.length === 0 ? <p role="status">No places found. Try a nearby town.</p>
      : search.data.places.map((p, i) => {
        const label = [p.name, p.admin1, p.country].filter(Boolean).join(', ')
        return <Button key={i} onClick={() => {
          setName(label); setLat(String(p.latitude)); setLon(String(p.longitude)); search.reset()
        }}>{label} · {p.latitude}, {p.longitude}</Button>
      }))}
    <form onSubmit={e => {
      e.preventDefault()
      save({ ...saved, units, latitude: Number(lat), longitude: Number(lon), placeName: name.trim() || null })
    }}>
      <label>Location label<input maxLength={200} value={name} onChange={e => setName(e.target.value)} /></label>
      <div className="weather-coordinates">
        <label>Latitude<input required type="number" min="-90" max="90" step="any" value={lat} onChange={e => setLat(e.target.value)} /></label>
        <label>Longitude<input required type="number" min="-180" max="180" step="any" value={lon} onChange={e => setLon(e.target.value)} /></label>
      </div>
      <label>Units<select value={units} onChange={e => setUnits(e.target.value === 'metric' ? 'metric' : 'imperial')}>
        <option value="metric">Metric (°C, km/h)</option><option value="imperial">Imperial (°F, mph)</option>
      </select></label>
      <div className="form-actions">
        <Button className="primary" type="submit">Save location and units</Button>
        {saved.latitude !== null && <Button onClick={() => save({ ...saved, placeName: null, latitude: null, longitude: null })}>Clear location</Button>}
      </div>
    </form>
  </fieldset>
}

export default function WeatherSettings() {
  const client = useQueryClient()
  const { data, error, refetch } = useQuery<Settings, CommandError>({
    ...localReadOptions, queryKey: settingsKey, queryFn: weather.settings,
  })
  const save = useMutation<Settings, CommandError, Settings>({
    ...localWriteOptions, mutationFn: weather.save,
    onSuccess: saved => client.setQueryData(settingsKey, saved),
    onSettled: () => client.invalidateQueries({ queryKey: weatherKey }),
  })
  return <Card>
    <h2>Weather</h2>
    <p className="muted">While enabled, Homebase sends your typed place to Open-Meteo when you search and your selected coordinates for forecasts every 30 minutes. No account or device location is used.</p>
    {error ? <ErrorNotice error={error}><Button onClick={() => void refetch()}>Retry</Button></ErrorNotice>
      : !data ? <p role="status">Loading weather settings…</p>
      : <>
        <label className="check-row">Enable weather
          <input type="checkbox" checked={data.enabled} disabled={save.isPending}
            onChange={e => save.mutate({ ...data, enabled: e.target.checked })} />
        </label>
        {data.enabled ? <Location key={data.revision} saved={data} save={save.mutate} pending={save.isPending} />
          : data.latitude !== null && <p className="muted">Enabling resumes forecasts for {data.placeName ?? [data.latitude, data.longitude].join(', ')}.</p>}
        {save.isSuccess && <p role="status">Weather settings saved.</p>}
        {save.error && <ErrorNotice error={save.error} />}
      </>}
    <small>Weather data by Open-Meteo.com · CC BY 4.0 · Non-commercial use</small>
  </Card>
}
