import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { renderToString } from 'react-dom/server'
import { describe, expect, it } from 'vitest'
import { HandoffDialog } from './ExternalCaptureReview'
import { buildCapture, filesFrom } from './logic'
import type { Attachment, Source } from './contracts'

describe('external capture review', () => {
  it('renders shared text as plain text with explicit save and discard actions', () => {
    const html = renderToString(<QueryClientProvider client={new QueryClient()}>
      <HandoffDialog entry={{
        id: 'pending-capture', sender: 'browser', text: '<img src="https://example.test/never">',
        url: 'https://example.test/path?q=%3Ctag%3E',
      }} remaining={2} onLater={() => {}} />
    </QueryClientProvider>)
    expect(html).toContain('Review shared capture')
    expect(html).toContain('Shared from a browser')
    expect(html).toContain('&lt;img')
    expect(html).not.toContain('<img')
    expect(html).not.toContain('href="https://example.test')
    expect(html).toContain('Save to Inbox')
    expect(html).toContain('Discard')
    expect(html).toContain('Review later')
    expect(html).toContain('Private capture')
  })
})

describe('explicit file capture gestures', () => {
  it('reads only the files carried by paste or drop and ignores empty transfers', () => {
    const file = new File(['Synthetic notes'], 'sample.txt', { type: 'text/plain' })
    expect(filesFrom(null)).toEqual([])
    expect(filesFrom({ files: [] } as unknown as DataTransfer)).toEqual([])
    expect(filesFrom({ files: [file] } as unknown as DataTransfer)).toEqual([file])
  })

  it.each<Source>(['paste', 'drop', 'file_import'])('passes the managed attachment id and %s provenance', source => {
    const attachment: Attachment = {
      id: 'attachment-id', name: 'sample.txt', mimeType: 'text/plain', byteSize: 15, createdAt: 100,
    }
    expect(buildCapture({ text: '', attachment, source, type: 'inbox', listId: '', tags: '' },
      'capture-id', 'operation-id')).toEqual({
      id: 'capture-id', source, attachmentId: 'attachment-id',
    })
  })
})
