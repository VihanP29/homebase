import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import { QueryClientProvider } from '@tanstack/react-query'
import App from './app/App'
import { ErrorBoundary } from './components/ui'
import { createQueryClient } from './features/settings/query'
import './styles/base.css'

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <ErrorBoundary label="Homebase">
      <QueryClientProvider client={createQueryClient()}>
        <App />
      </QueryClientProvider>
    </ErrorBoundary>
  </StrictMode>,
)
