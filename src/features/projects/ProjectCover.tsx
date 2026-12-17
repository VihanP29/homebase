import { useEffect, useState } from 'react'
import { useQuery } from '@tanstack/react-query'
import type { CommandError } from '../../lib/contracts'
import { captureClient } from '../capture/client'
import { localReadOptions } from '../settings/query'
import { artFor } from './rules'

/**
 * A project's cover image from managed attachments, or calm abstract art
 * (a category tint from the design system) when it has none or it fails.
 */
export function ProjectCover({ projectId, attachmentId, className = '' }: {
  projectId: string; attachmentId: string | null; className?: string
}) {
  const bytes = useQuery<ArrayBuffer, CommandError>({
    ...localReadOptions,
    refetchOnWindowFocus: false,
    refetchOnMount: false,
    staleTime: Infinity,
    queryKey: ['attachments', 'bytes', attachmentId],
    queryFn: () => captureClient.readAttachment(attachmentId!),
    enabled: attachmentId !== null,
  })
  const [url, setUrl] = useState<string | null>(null)
  useEffect(() => {
    if (!bytes.data || attachmentId === null) { setUrl(null); return }
    const next = URL.createObjectURL(new Blob([bytes.data]))
    setUrl(next)
    return () => URL.revokeObjectURL(next)
  }, [bytes.data, attachmentId])
  return <div className={`project-cover ${className}`} data-art={artFor(projectId)} aria-hidden="true">
    {url ? <img src={url} alt="" /> : <svg viewBox="0 0 120 60" preserveAspectRatio="none">
      <path d="M0 44 L26 22 L44 34 L66 12 L92 36 L120 20 L120 60 L0 60 Z" className="art-far" />
      <path d="M0 52 L30 36 L52 46 L80 30 L120 48 L120 60 L0 60 Z" className="art-near" />
    </svg>}
  </div>
}
