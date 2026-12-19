// Owner: Agent O (M5). A small, safe Markdown preview: headings, paragraphs,
// bullet and numbered lists, quotes, bold, italic, inline code and web links.
// Everything renders as React text nodes (never HTML); links open through the
// native external-URL command, which accepts web URLs only.
import type { ReactNode } from 'react'
import { openExternal } from '../../lib/native'

export type Block =
  | { kind: 'heading'; level: 1 | 2 | 3; text: string }
  | { kind: 'paragraph'; text: string }
  | { kind: 'bullets'; items: string[] }
  | { kind: 'numbered'; items: string[] }
  | { kind: 'quote'; text: string }

export type Inline =
  | { kind: 'text'; text: string }
  | { kind: 'bold'; text: string }
  | { kind: 'italic'; text: string }
  | { kind: 'code'; text: string }
  | { kind: 'link'; text: string; url: string }

/** Splits Markdown text into blocks. Unknown syntax stays as text. */
export function parseBlocks(source: string): Block[] {
  const blocks: Block[] = []
  let paragraph: string[] = []
  const flush = () => {
    if (paragraph.length) blocks.push({ kind: 'paragraph', text: paragraph.join(' ') })
    paragraph = []
  }
  for (const raw of source.split('\n')) {
    const line = raw.trimEnd()
    const heading = /^(#{1,3})\s+(.*)$/.exec(line)
    const bullet = /^\s*[-*+]\s+(.*)$/.exec(line)
    const numbered = /^\s*\d+[.)]\s+(.*)$/.exec(line)
    const quote = /^>\s?(.*)$/.exec(line)
    if (line.trim() === '') { flush(); continue }
    if (heading) { flush(); blocks.push({ kind: 'heading', level: heading[1].length as 1 | 2 | 3, text: heading[2] }); continue }
    const last = blocks[blocks.length - 1]
    if (bullet) {
      flush()
      if (last?.kind === 'bullets' && paragraph.length === 0) last.items.push(bullet[1])
      else blocks.push({ kind: 'bullets', items: [bullet[1]] })
      continue
    }
    if (numbered) {
      flush()
      if (last?.kind === 'numbered') last.items.push(numbered[1])
      else blocks.push({ kind: 'numbered', items: [numbered[1]] })
      continue
    }
    if (quote) {
      flush()
      if (last?.kind === 'quote') last.text += ' ' + quote[1]
      else blocks.push({ kind: 'quote', text: quote[1] })
      continue
    }
    paragraph.push(line.trim())
  }
  flush()
  return blocks
}

const webUrl = /^https?:\/\/[^\s]+$/i

/** Splits a line into inline runs. Links keep only http(s) targets. */
export function parseInline(text: string): Inline[] {
  const out: Inline[] = []
  const pattern = /\*\*([^*]+)\*\*|`([^`]+)`|\[([^\]]+)\]\(([^)\s]+)\)|\*([^*]+)\*|_([^_]+)_/g
  let last = 0
  for (let match = pattern.exec(text); match; match = pattern.exec(text)) {
    if (match.index > last) out.push({ kind: 'text', text: text.slice(last, match.index) })
    if (match[1] !== undefined) out.push({ kind: 'bold', text: match[1] })
    else if (match[2] !== undefined) out.push({ kind: 'code', text: match[2] })
    else if (match[3] !== undefined) {
      out.push(webUrl.test(match[4]) ? { kind: 'link', text: match[3], url: match[4] } : { kind: 'text', text: match[0] })
    } else out.push({ kind: 'italic', text: match[5] ?? match[6] })
    last = match.index + match[0].length
  }
  if (last < text.length) out.push({ kind: 'text', text: text.slice(last) })
  return out
}

function Inline({ text }: { text: string }) {
  return <>{parseInline(text).map((run, index): ReactNode => {
    switch (run.kind) {
      case 'text': return <span key={index}>{run.text}</span>
      case 'bold': return <strong key={index}>{run.text}</strong>
      case 'italic': return <em key={index}>{run.text}</em>
      case 'code': return <code key={index}>{run.text}</code>
      case 'link': return <a key={index} href={run.url} onClick={event => { event.preventDefault(); void openExternal(run.url).catch(() => undefined) }}>{run.text}</a>
    }
  })}</>
}

export function MarkdownPreview({ source }: { source: string }) {
  const blocks = parseBlocks(source)
  if (blocks.length === 0) return <p className="muted">Nothing written yet.</p>
  return <div className="journal-preview">{blocks.map((block, index) => {
    switch (block.kind) {
      case 'heading': {
        const Tag = (['h2', 'h3', 'h4'] as const)[block.level - 1]
        return <Tag key={index}><Inline text={block.text} /></Tag>
      }
      case 'paragraph': return <p key={index}><Inline text={block.text} /></p>
      case 'quote': return <blockquote key={index}><Inline text={block.text} /></blockquote>
      case 'bullets': return <ul key={index}>{block.items.map((item, at) => <li key={at}><Inline text={item} /></li>)}</ul>
      case 'numbered': return <ol key={index}>{block.items.map((item, at) => <li key={at}><Inline text={item} /></li>)}</ol>
    }
  })}</div>
}
