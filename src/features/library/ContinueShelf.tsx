// Owner: Agent N (M4). "Continue" shelf for the Library page and a row
// meta for resource rows: resources with a resume position, latest first,
// with a Continue action that opens the resource and records the visit.
import { useState } from 'react'
import { Button } from '../../components/ui'
import type { Resource } from '../resources/contracts'
import { typeLabels } from '../resources/logic'
import { useLibrary, useRecordOpened } from '../resources/query'
import { continueResources, detailsFor, formatMinutes, resourceHref } from './logic'
import { openFailure, openResource } from './open'
import { useLibraryOverview } from './query'
import './library.css'

/** Hidden when nothing is in progress; the Library list stays the main view. */
export function ContinueShelf({ limit = 4 }: { limit?: number }) {
  const overview = useLibraryOverview()
  const library = useLibrary()
  const items = continueResources(overview.data, library.data?.resources).slice(0, limit)
  if (items.length === 0) return null
  return <section className="library-continue" aria-labelledby="library-continue-title">
    <h2 id="library-continue-title" className="library-section-title">Continue</h2>
    <ul className="library-continue-list">
      {items.map(resource => <ContinueItem key={resource.id} resource={resource}
        position={detailsFor(overview.data, resource.id)?.resumePosition ?? ''}
        minutes={detailsFor(overview.data, resource.id)?.estimatedMinutes ?? null} />)}
    </ul>
  </section>
}

function ContinueItem({ resource, position, minutes }: { resource: Resource; position: string; minutes: number | null }) {
  const opened = useRecordOpened()
  const [failed, setFailed] = useState(false)
  const resume = async () => {
    setFailed(false)
    try {
      await openResource(resource)
      opened.mutate(resource.id)
    } catch {
      setFailed(true)
    }
  }
  return <li className="library-continue-item">
    <a className="library-continue-title" href={resourceHref(resource.id)}>{resource.title}</a>
    <span className="muted small">{typeLabels[resource.contentType]} · at {position}{minutes !== null && ` · ${formatMinutes(minutes)}`}</span>
    <Button className="primary" aria-label={`Continue ${resource.title} at ${position}`} onClick={() => void resume()}>Continue</Button>
    {failed && <p className="field-error" role="alert">{openFailure(resource.kind)}</p>}
  </li>
}

/** Chips for a Library row: estimated time and resume position. */
export function ResourceRowMeta({ resourceId }: { resourceId: string }) {
  const overview = useLibraryOverview()
  const details = detailsFor(overview.data, resourceId)
  if (!details || (details.estimatedMinutes === null && details.resumePosition === null)) return null
  return <>
    {details.estimatedMinutes !== null && <span className="chip" title="Estimated time">{formatMinutes(details.estimatedMinutes)}</span>}
    {details.resumePosition !== null && <span className="chip" title="Where you stopped">At {details.resumePosition}</span>}
  </>
}
