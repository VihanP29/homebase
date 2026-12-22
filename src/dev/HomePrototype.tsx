import { useState } from 'react'
import { createRoot } from 'react-dom/client'
import { QueryClientProvider } from '@tanstack/react-query'
import App from '../app/App'
import { Button, ErrorBoundary } from '../components/ui'
import { CaptureForm } from '../features/capture/CaptureForm'
import { Dialog } from '../features/home/Dialog'
import HomePage from '../features/home/HomePage'
import { createQueryClient } from '../features/settings/query'
import { installHomeFixtures } from './homePrototypeFixtures'
import '../styles/base.css'
import './home-prototype.css'

function PrototypeHome() {
  const [capture, setCapture] = useState(false)
  const [notice, setNotice] = useState('')
  const hour = new Date().getHours()
  const greeting = hour < 12 ? 'Good morning' : hour < 18 ? 'Good afternoon' : 'Good evening'

  return <>
    <HomePage heading={`${greeting}, Alex`} viewActions={
      <Button className="primary prototype-capture" onClick={() => { setCapture(true); setNotice('') }}>
        <span aria-hidden="true">+</span> Capture
      </Button>
    } />
    <p className="prototype-capture-status" role="status">{notice}</p>
    {capture && <Dialog title="Quick capture" onClose={() => setCapture(false)}
      actions={<Button onClick={() => setCapture(false)}>Close</Button>}>
      <CaptureForm source="quick_capture" onSaved={() => { setCapture(false); setNotice('Saved to Inbox') }} />
    </Dialog>}
  </>
}

// Vite's dev server serves this separate HTML entry. The Tauri entry never installs fake IPC.
if (import.meta.env.DEV) {
  const theme = new URLSearchParams(location.search).get('theme') === 'dark' ? 'dark' : 'light'
  installHomeFixtures(theme)
  createRoot(document.getElementById('root')!).render(
    <ErrorBoundary label="Home prototype">
      <QueryClientProvider client={createQueryClient()}>
        <App homePreview={<PrototypeHome />} />
      </QueryClientProvider>
    </ErrorBoundary>,
  )
}
