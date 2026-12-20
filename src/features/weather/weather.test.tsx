import { describe, expect, it } from 'vitest'
import { renderToStaticMarkup } from 'react-dom/server'
import { QueryClientProvider } from '@tanstack/react-query'
import fixture from '../../../contracts/fixtures/weather.json'
import { createQueryClient } from '../settings/query'
import { isWeather, isResults, isSettings, weatherKey } from './client'
import WeatherSettings from './WeatherSettings'
import { viewKey, weatherWidget } from './WeatherWidget'

const { view } = fixture
function widget(data: unknown) {
  const client = createQueryClient()
  if (data) client.setQueryData(viewKey, data)
  return renderToStaticMarkup(<QueryClientProvider client={client}><weatherWidget.View config={weatherWidget.defaultConfig()} /></QueryClientProvider>)
}

describe('opt-in weather', () => {
  it('checks native replies and stores no location in widget config', () => {
    expect(isWeather(view)).toBe(true)
    expect(isWeather({ ...view, forecast: { ...view.forecast, hourly: [null] } })).toBe(false)
    expect(isResults(fixture.placeSearch)).toBe(true)
    expect(isSettings(fixture.settings)).toBe(true)
    const config = weatherWidget.defaultConfig()
    expect(weatherWidget.decode(1, config)).toEqual(config)
    expect(weatherWidget.decode(2, config)).toBeUndefined()
    expect(weatherWidget.decode(1, { ...config, latitude: 1 })).toBeUndefined()
  })
  it('shows the cached hours, week, attribution and failure together', () => {
    const html = widget({ ...view, freshness: 'stale', lastError: 'offline' })
    for (const text of ['Stale', 'Offline', 'Updated', 'Overcast', '12:00', 'Thunderstorms', 'Weather data by Open-Meteo.com']) expect(html).toContain(text)
  })
  it('distinguishes initial, empty, error, off and unconfigured states', () => {
    expect(widget(null)).toContain('Loading weather')
    expect(widget({ ...view, forecast: null, lastError: 'http' })).toContain('No forecast')
    expect(widget({ ...view, status: 'not_configured' })).toContain('Choose a location')
    expect(widget({ ...view, status: 'disabled' })).not.toContain('Testville')
    const client = createQueryClient()
    client.setQueryData([...weatherKey, 'settings'], { ...fixture.settings, enabled: false })
    const html = renderToStaticMarkup(<QueryClientProvider client={client}><WeatherSettings /></QueryClientProvider>)
    expect(html).toContain('Enable weather')
    expect(html).not.toContain('City or place')
  })
})
