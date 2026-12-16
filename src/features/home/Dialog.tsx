import { useEffect, useId, useRef, useState, type ReactNode } from 'react'
import { Button } from '../../components/ui'

/**
 * Modal built on the native <dialog> (focus trap, Escape and inert page come
 * from the platform). Focus returns to the element that opened it.
 */
export function Dialog({ title, children, actions, onClose, className = '' }: {
  title: string; children: ReactNode; actions?: ReactNode; onClose: () => void; className?: string
}) {
  const ref = useRef<HTMLDialogElement>(null)
  const id = useId()
  useEffect(() => {
    const dialog = ref.current
    const opener = document.activeElement instanceof HTMLElement ? document.activeElement : null
    if (dialog && !dialog.open) dialog.showModal()
    return () => {
      if (dialog?.open) dialog.close()
      opener?.focus({ preventScroll: true })
    }
  }, [])
  return <dialog ref={ref} className={`home-dialog ${className}`} aria-labelledby={id}
    onCancel={event => { event.preventDefault(); onClose() }}>
    <h2 id={id}>{title}</h2>
    <div className="home-dialog-body">{children}</div>
    {actions && <div className="form-actions home-dialog-actions">{actions}</div>}
  </dialog>
}

export function ConfirmDialog({ title, message, confirm, cancel = 'Keep editing', danger, onConfirm, onClose }: {
  title: string; message: ReactNode; confirm: string; cancel?: string; danger?: boolean; onConfirm: () => void; onClose: () => void
}) {
  return <Dialog title={title} onClose={onClose} actions={<>
    <Button onClick={onClose} autoFocus>{cancel}</Button>
    <Button className={danger ? 'danger' : 'primary'} onClick={onConfirm}>{confirm}</Button>
  </>}>{typeof message === 'string' ? <p>{message}</p> : message}</Dialog>
}

/** Disclosure menu of actions. Escape or an outside click closes it. */
export function Menu({ label, children }: { label: string; children: (close: () => void) => ReactNode }) {
  const [open, setOpen] = useState(false)
  const root = useRef<HTMLDivElement>(null)
  const button = useRef<HTMLButtonElement>(null)
  const id = useId()
  useEffect(() => {
    if (!open) return
    const outside = (event: PointerEvent) => { if (!root.current?.contains(event.target as Node)) setOpen(false) }
    const escape = (event: KeyboardEvent) => {
      if (event.key === 'Escape') { event.stopPropagation(); setOpen(false); button.current?.focus() }
    }
    document.addEventListener('pointerdown', outside)
    root.current?.addEventListener('keydown', escape)
    const node = root.current
    node?.querySelector<HTMLElement>('.home-menu-list button, .home-menu-list a')?.focus()
    return () => { document.removeEventListener('pointerdown', outside); node?.removeEventListener('keydown', escape) }
  }, [open])
  const close = () => { setOpen(false); button.current?.focus() }
  return <div className="home-menu" ref={root}>
    <button ref={button} type="button" className="button home-icon" aria-label={label} aria-expanded={open} aria-controls={id}
      onClick={() => setOpen(value => !value)}>⋯</button>
    {open && <div className="home-menu-list" id={id}>{children(close)}</div>}
  </div>
}
