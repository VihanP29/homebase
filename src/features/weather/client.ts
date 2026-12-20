import { useEffect } from 'react'
import { useQueryClient } from '@tanstack/react-query'
import { command, listenForChange } from '../../lib/native'
import { record } from '../../widgets/registry'

type Units = 'metric' | 'imperial'
export type Settings = {
  enabled: boolean; placeName: string | null; latitude: number | null; longitude: number | null
  units: Units; updatedAt: number; revision: number
}
export type Place = { name: string; admin1: string | null; country: string | null; latitude: number; longitude: number }
export type Results = { places: Place[]; error: string | null }
type Reading = { time: string; code: number; temperature: number }
export type WeatherView = {
  settings: Settings; status: 'ready' | 'disabled' | 'not_configured'
  freshness: 'fresh' | 'stale' | 'never'; fetchedAt: number | null; lastError: string | null
  forecast: {
    current: Reading & { apparentTemperature: number | null; humidity: number | null; windSpeed: number | null }
    hourly: Reading[]
    daily: { date: string; code: number; max: number; min: number; precipitationProbability: number | null }[]
  } | null
  attribution: { text: string; url: string }
}
const text = (v: unknown) => v === null || typeof v === 'string'
const number = (v: unknown) => v === null || Number.isFinite(v)
export function isSettings(value: unknown): value is Settings {
  const s = record(value)
  return !!s && typeof s.enabled === 'boolean' && text(s.placeName) && number(s.latitude) && number(s.longitude)
    && (s.latitude === null) === (s.longitude === null) && (s.units === 'metric' || s.units === 'imperial')
    && Number.isSafeInteger(s.updatedAt) && Number.isSafeInteger(s.revision)
}
export function isResults(value: unknown): value is Results {
  const r = record(value)
  return !!r && text(r.error) && Array.isArray(r.places) && r.places.every(p => p && typeof p.name === 'string'
    && text(p.country) && text(p.admin1) && Number.isFinite(p.latitude) && Number.isFinite(p.longitude))
}
function reading(v: unknown) {
  const r = record(v)
  return !!r && typeof r.time === 'string' && Number.isInteger(r.code) && Number.isFinite(r.temperature)
}
export function isWeather(value: unknown): value is WeatherView {
  const v = record(value)
  if (!v || !isSettings(v.settings) || !number(v.fetchedAt) || !text(v.lastError)
    || !['ready', 'disabled', 'not_configured'].includes(String(v.status))
    || !['fresh', 'stale', 'never'].includes(String(v.freshness))
    || record(v.attribution)?.text !== 'Weather data by Open-Meteo.com'
    || record(v.attribution)?.url !== 'https://open-meteo.com/') return false
  if (v.forecast === null) return true
  const f = record(v.forecast)
  const c = record(f?.current)
  return v.status === 'ready' && v.settings.enabled && v.fetchedAt !== null && !!f && !!c && reading(c)
    && number(c.apparentTemperature) && number(c.humidity) && number(c.windSpeed)
    && Array.isArray(f.hourly) && f.hourly.every(reading) && Array.isArray(f.daily)
    && f.daily.every(d => d && typeof d.date === 'string' && Number.isInteger(d.code)
      && number(d.precipitationProbability) && Number.isFinite(d.min) && Number.isFinite(d.max))
}

export const weatherKey = ['weather'] as const
export const weather = {
  read: () => command('get_weather', undefined, isWeather),
  settings: () => command('get_weather_settings', undefined, isSettings),
  search: (query: string) => command('search_weather_places', { query: { query } }, isResults),
  save: ({ revision, updatedAt: _, ...fields }: Settings) =>
    command('update_weather_settings', { update: { ...fields, expectedRevision: revision } }, isSettings),
  refresh: () => command('refresh_weather', undefined, (v): v is boolean => typeof v === 'boolean'),
}

export function useWeatherEvents() {
  const client = useQueryClient()
  useEffect(() => {
    const stop = listenForChange('weather', () => void client.invalidateQueries({ queryKey: weatherKey }))
      .catch(() => undefined)
    return () => { void stop.then(fn => fn?.()) }
  }, [client])
}
