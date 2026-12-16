import { Component, type ButtonHTMLAttributes, type ReactNode } from 'react'
import type { CommandError } from '../lib/contracts'

export function Button({ className = '', ...props }: ButtonHTMLAttributes<HTMLButtonElement>) {
  return <button type="button" className={`button ${className}`} {...props} />
}

export function Card({ children, className = '' }: { children: ReactNode; className?: string }) {
  return <section className={`card ${className}`}>{children}</section>
}

const messages: Record<CommandError['code'], string> = {
  validation: 'Check the entered values and try again.',
  not_found: 'This item no longer exists. It may have been archived.',
  conflict: 'This changed elsewhere. Reload the saved values before saving again.',
  permission: 'Homebase denied access to this data.',
  unavailable: 'Homebase couldn’t reach its local database. Open the desktop app or retry in this window.',
  unexpected: 'Homebase couldn’t complete the request.',
}

export function ErrorNotice({ error, children }: { error: CommandError; children?: ReactNode }) {
  return <div className="notice">
    <p role="alert">{messages[error.code]}</p>
    {children}
  </div>
}

export class ErrorBoundary extends Component<{ children: ReactNode; label: string }, { failed: boolean }> {
  state = { failed: false }

  static getDerivedStateFromError() {
    return { failed: true }
  }

  render() {
    if (!this.state.failed) return this.props.children
    return <div className="notice">
      <p role="alert">{this.props.label} couldn’t open.</p>
      <Button onClick={() => this.setState({ failed: false })}>Try again</Button>
    </div>
  }
}
