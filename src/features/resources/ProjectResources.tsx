// Owner: Agent J (M3). Ready-to-mount project Resources section (Agent H's
// project page mounts it after integration): the project's linked resources
// with unlink controls, and the ResourcePicker to link or add more. Resources
// stay canonical; unlinking never deletes one.
import { useState } from 'react'
import { href } from '../../app/routes'
import { Button, ErrorNotice } from '../../components/ui'
import { ResourcePicker } from './ResourcePicker'
import { iconFor, resourceMessage, subtitle, typeLabels } from './logic'
import { useLinkProject, useProjectResources, useUnlinkProject } from './query'
import './resources.css'

export function ProjectResources({ projectId, readOnly = false }: { projectId: string; readOnly?: boolean }) {
  const { resources, error, refetch } = useProjectResources(projectId)
  const link = useLinkProject()
  const unlink = useUnlinkProject()
  const [picking, setPicking] = useState(false)
  const failure = link.error ?? unlink.error

  return <section className="project-resources" aria-label="Project resources">
    {!resources ? error
      ? <ErrorNotice error={error}><Button onClick={() => void refetch()}>Retry</Button></ErrorNotice>
      : <p className="muted" role="status">Loading resources…</p>
      : resources.length === 0
        ? <p className="muted">No resources linked yet.{readOnly ? '' : ' Link one from your Library or add a link or file.'}</p>
        : <ul className="resource-list">
          {resources.map(resource => <li key={resource.id} className="resource-row">
            <span className={`resource-icon type-${resource.contentType}`} aria-hidden="true">{iconFor(resource.contentType)}</span>
            <span className="resource-row-main">
              <a className="resource-row-title" href={href('library', resource.id)}>{resource.title}</a>
              <span className="muted small">{subtitle(resource)}</span>
            </span>
            <span className="chip">{typeLabels[resource.contentType]}</span>
            {!readOnly && <Button aria-label={`Unlink ${resource.title}`} disabled={unlink.isPending}
              onClick={() => unlink.mutate({ resourceId: resource.id, projectId })}>Unlink</Button>}
          </li>)}
        </ul>}
    {failure && <p className="field-error" role="alert">{resourceMessage(failure)}</p>}
    {!readOnly && (picking
      ? <ResourcePicker autoFocus projectId={projectId} label="Link a resource"
        exclude={resources?.map(resource => resource.id) ?? []}
        onPick={resourceId => link.mutate({ resourceId, projectId }, { onSuccess: () => setPicking(false) })}
        onCancel={() => setPicking(false)} />
      : <Button onClick={() => setPicking(true)}>+ Link resource</Button>)}
  </section>
}

