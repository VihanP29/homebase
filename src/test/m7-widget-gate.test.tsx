import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { renderToStaticMarkup } from 'react-dom/server'
import { describe, expect, it } from 'vitest'
import { loadWidget, widgetTypes } from '../widgets/catalog'

describe('M7 dashboard release gate', () => {
  it.each(widgetTypes)('opens $id from persisted defaults without a live provider', type => {
    const config = JSON.parse(JSON.stringify(type.defaultConfig()))
    const loaded = loadWidget(type.id, type.version, config)
    expect(loaded?.config).toEqual(config)
    const client = new QueryClient({ defaultOptions: { queries: { retry: false, networkMode: 'always' } } })
    const render = (settings: boolean) => renderToStaticMarkup(
      <QueryClientProvider client={client}>
        {settings ? type.renderSettings?.(config, () => {}) : type.render(config, () => {})}
      </QueryClientProvider>,
    )
    expect(render(false), type.id).not.toBe('')
    if (type.renderSettings) expect(render(true), type.id).not.toBe('')
  })
})
