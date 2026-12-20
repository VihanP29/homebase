import { useState, type FormEvent } from 'react'
import { href } from '../../app/routes'
import { Button } from '../../components/ui'
import type { InboxItem } from '../capture/contracts'
import { Dialog } from '../home/Dialog'
import type { Collection, InboxConversion } from './contracts'
import { CollectionField, ShoppingError } from './forms'
import { itemRoute } from './logic'
import { shoppingClient, useShopping, useShoppingWrite } from './query'

export function ConvertToShoppingButton({ item, onConverted }: {
  item: InboxItem; onConverted?: (result: InboxConversion) => void
}) {
  const convert = useShoppingWrite(shoppingClient.convert, true)
  const [open, setOpen] = useState(false)
  const [collection, setCollection] = useState<Collection>('groceries')
  const [name, setName] = useState('')
  const [ids] = useState(() => ({ operationId: crypto.randomUUID(), shoppingItemId: crypto.randomUUID() }))
  const needsName = item.privacy === 'private' || (!item.text?.trim() && !item.url)
  if (item.state !== 'inbox' || item.conversion !== null) return null
  const submit = (event: FormEvent) => {
    event.preventDefault()
    if (convert.isPending || (needsName && !name.trim())) return
    convert.mutate({ ...ids, itemId: item.id, expectedRevision: item.revision, collection,
      ...(name.trim() ? { name } : {}),
    }, { onSuccess: result => { setOpen(false); onConverted?.(result) } })
  }
  return <>
    <Button onClick={() => setOpen(true)}><span aria-hidden="true">⊞</span> Shopping</Button>
    {open && <Dialog title="Convert to a shopping item" onClose={() => { if (!convert.isPending) setOpen(false) }}>
      <form onSubmit={submit}>
        <label className="stacked-field">{needsName ? 'Item name' : 'Item name (optional)'}
          <input value={name} onChange={event => setName(event.target.value)} required={needsName} maxLength={200} autoFocus />
        </label>
        {item.privacy === 'private' && <p className="muted small">Enter the name you want to share with Shopping and Search.</p>}
        <CollectionField value={collection} onChange={setCollection} disabled={convert.isPending} />
        <ShoppingError error={convert.error} />
        <div className="form-actions">
          <Button disabled={convert.isPending} onClick={() => setOpen(false)}>Cancel</Button>
          <Button type="submit" className="primary" disabled={convert.isPending || (needsName && !name.trim())}>
            {convert.isPending ? 'Converting…' : 'Add to shopping'}
          </Button>
        </div>
      </form>
    </Dialog>}
  </>
}

export function ShoppingConversionInfo({ itemId }: { itemId: string }) {
  const shopping = useShopping()
  const item = shopping.data?.items.find(value => value.inboxItemId === itemId)
  if (!item) return null
  return <p className="conversion-info">Converted to a shopping item.{' '}
    <a href={href('shopping', itemRoute(item.id))}>Open in Shopping</a>
  </p>
}
