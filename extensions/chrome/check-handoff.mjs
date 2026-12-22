import { readFileSync } from 'node:fs'
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { pageHandoff } from './handoff.mjs'

test('manifest only requests user-scoped tab access', () => {
  const manifest = JSON.parse(readFileSync(new URL('./manifest.json', import.meta.url)))
  assert.deepEqual(manifest.permissions, ['activeTab'])
  for (const key of ['host_permissions', 'content_scripts', 'background', 'optional_host_permissions']) {
    assert.equal(Object.hasOwn(manifest, key), false)
  }
})

test('encodes exact web URL and bounded title as text', () => {
  const url = 'https://example.test/a?q=one+two&term=%23#example'
  const page = pageHandoff({ url, title: '  Synthetic 🚀 sample\n!  ' })
  const handoff = new URL(page.href)
  assert.equal(`${handoff.protocol}//${handoff.host}${handoff.pathname}`, 'homebase-capture://review/v1')
  assert.equal(handoff.searchParams.get('sender'), 'browser')
  assert.equal(handoff.searchParams.get('url'), url)
  assert.equal(handoff.searchParams.get('text'), 'Synthetic 🚀 sample !')
  const long = pageHandoff({ url, title: '🚀'.repeat(1000) })
  assert.equal(long.title, '🚀'.repeat(512))
})

test('rejects local files, credentials, non-web URLs and oversized links', () => {
  for (const url of [undefined, 'file:///tmp/capture', 'chrome://settings', 'javascript:alert(1)',
    'https://user:secret@example.test/', 'https://example.test/a b', `https://example.test/${'a'.repeat(2048)}`]) {
    assert.equal(pageHandoff({ url, title: 'sample' }), undefined)
  }
})
