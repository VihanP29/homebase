// Owner: Agent B. Main-window handler for `appEvents.openCapture` (command
// palette and other in-app triggers). Mount once in the main window shell.
import { useEffect } from 'react'
import { appEvents } from '../../app/routes'
import { captureClient } from './client'

/** Optional `detail.text` pre-fills the Quick Capture window. */
export function openCaptureText(event: Event): string | undefined {
  const detail = (event as CustomEvent<unknown>).detail
  if (detail !== null && typeof detail === 'object' && 'text' in detail && typeof detail.text === 'string') {
    return detail.text.slice(0, 20_000)
  }
}

export function useOpenCaptureEvents(onError?: () => void) {
  useEffect(() => {
    const open = (event: Event) => {
      captureClient.showWindow(openCaptureText(event)).catch(() => onError?.())
    }
    window.addEventListener(appEvents.openCapture, open)
    return () => window.removeEventListener(appEvents.openCapture, open)
  }, [onError])
}
