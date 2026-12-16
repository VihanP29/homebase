import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import { QueryClientProvider } from '@tanstack/react-query'
import App from './app/App'
import CaptureWindow from './features/capture/CaptureWindow'
import { ErrorBoundary } from './components/ui'
import { createQueryClient } from './features/settings/query'
import './styles/base.css'

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <ErrorBoundary label="Homebase">
      <QueryClientProvider client={createQueryClient()}>
        {new URLSearchParams(location.search).get('window') === 'capture' ? <CaptureWindow /> : <App />}
      </QueryClientProvider>
    </ErrorBoundary>
  </StrictMode>,
)
