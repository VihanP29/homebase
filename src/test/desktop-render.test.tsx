import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import type { ReactNode } from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { describe, expect, it, vi } from 'vitest'
import App from '../app/App'
import DesktopSettings, { desktopKey } from '../features/settings/DesktopSettings'

function render(node: ReactNode, seed?: (client: QueryClient) => void) {
  const client = new QueryClient()
  seed?.(client)
  return renderToStaticMarkup(<QueryClientProvider client={client}>{node}</QueryClientProvider>)
}

describe('desktop settings', () => {
  const initial = { keepRunningInMenuBar: false, revision: 0, supported: true, active: false }

  it('shows the opt-in unchecked and explains closing versus quitting', () => {
    const html = render(<DesktopSettings />, client => client.setQueryData(desktopKey, initial))
    expect(html).toContain('Keep Homebase running in the menu bar')
    expect(html).toContain('Closing the main window hides it'.toLowerCase())
    expect(html).not.toContain('checked=""')
    expect(html).not.toContain('Retry menu bar item')
  })

  it('offers a retry when opting in succeeded but the native item could not start', () => {
    const html = render(<DesktopSettings />, client =>
      client.setQueryData(desktopKey, { ...initial, keepRunningInMenuBar: true }))
    expect(html).toContain('checked=""')
    expect(html).toContain('Closing the main window will quit Homebase')
    expect(html).toContain('Retry menu bar item')
  })

  it('has a loading announcement and omits the macOS control when unsupported', () => {
    expect(render(<DesktopSettings />)).toContain('Loading menu bar settings')
    expect(render(<DesktopSettings />, client => client.setQueryData(desktopKey, { ...initial, supported: false })))
      .toBe('')
  })
})

describe('desktop shell', () => {
  it('renders a skip action before the workspace navigation and a named main landmark', () => {
    vi.stubGlobal('location', { hash: '#home' })
    try {
      const html = render(<App />)
      expect(html.indexOf('Skip to workspace')).toBeLessThan(html.indexOf('aria-label="Workspaces"'))
      expect(html).toContain('<main id="main" tabindex="-1" aria-label="Home">')
      expect(html).toContain('aria-label="Search Homebase"')
    } finally {
      vi.unstubAllGlobals()
    }
  })
})
