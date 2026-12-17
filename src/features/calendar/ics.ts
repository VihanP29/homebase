/** ICS file helpers for the calendar UI (owner: Agent E). */
import { maxIcsBytes, type ImportCode, type ImportReport } from './contracts'

/**
 * Reads a user-picked `.ics` file as text. The webview's file input needs no
 * native permission; the size bound matches the Rust parser's.
 */
export async function readIcsFile(file: Pick<File, 'size' | 'text' | 'name'>): Promise<string> {
  if (file.size > maxIcsBytes) throw new Error('too_large')
  return file.text()
}

export const exportFileName = (today: string) => `homebase-calendar-${today}.ics`

/** Saves exported text through a temporary blob link (no file-system permission). */
export function downloadText(text: string, name: string, doc: Document = document) {
  const url = URL.createObjectURL(new Blob([text], { type: 'text/calendar;charset=utf-8' }))
  const link = doc.createElement('a')
  link.href = url
  link.download = name
  link.hidden = true
  doc.body.append(link)
  link.click()
  link.remove()
  setTimeout(() => URL.revokeObjectURL(url), 60_000)
}

export const importMessages: Record<ImportCode, string> = {
  unsupported_rule: 'Its repeat rule isn’t supported, so only the first occurrence was imported.',
  unknown_time_zone: 'Its time zone wasn’t recognized; your current time zone was used.',
  cancelled: 'It was marked cancelled and was skipped.',
  task_deadline: 'It is a Homebase task deadline and was skipped (tasks keep their own due dates).',
  todo: 'To-dos (VTODO) aren’t imported as events.',
  invalid_event: 'Its date or time couldn’t be read, so it was skipped.',
  duplicate_uid: 'It repeats another event’s UID in the same file and was skipped.',
  orphan_override: 'It changes an occurrence that isn’t in the file’s repeating event and was skipped.',
}

export function importSummary(report: ImportReport): string {
  const parts = [`${report.created} added`, `${report.updated} updated`, `${report.unchanged} unchanged`]
  if (report.skipped > 0) parts.push(`${report.skipped} skipped`)
  return parts.join(' · ')
}
