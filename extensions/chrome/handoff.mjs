const MAX_URL_BYTES = 2048
const MAX_TITLE_BYTES = 2048
const encoder = new TextEncoder()

function boundedTitle(value) {
  const title = typeof value === 'string' ? value.replace(/[\u0000-\u001f\u007f-\u009f]/g, ' ').trim() : ''
  let result = ''
  let bytes = 0
  // Inspect at most MAX_TITLE_BYTES code points and keep surrogate pairs intact.
  for (const character of title) {
    bytes += encoder.encode(character).length
    if (bytes > MAX_TITLE_BYTES) break
    result += character
  }
  return result.trim()
}

export function pageHandoff(tab) {
  const value = tab?.url
  if (typeof value !== 'string' || value.length > MAX_URL_BYTES || encoder.encode(value).length > MAX_URL_BYTES
    || !/^https?:\/\//i.test(value) || /[\s<>"\\]/.test(value)) return undefined

  let parsed
  try {
    parsed = new URL(value)
  } catch {
    return undefined
  }
  if (!parsed.hostname || parsed.port === '0' || parsed.username || parsed.password) return undefined

  const title = boundedTitle(tab.title)
  const query = new URLSearchParams({ sender: 'browser', url: value })
  if (title) query.set('text', title)
  return { title, url: value, href: `homebase-capture://review/v1?${query}` }
}
