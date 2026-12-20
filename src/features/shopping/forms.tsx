import { useState, type FormEvent } from 'react'
import { Button } from '../../components/ui'
import type { CommandError } from '../../lib/contracts'
import { toDecimal } from '../../lib/money'
import { Dialog } from '../home/Dialog'
import { localDate } from '../tasks/views'
import { collections, type Collection, type ShoppingItem, type ShoppingOverview } from './contracts'
import { collectionLabels, parsePrice, revisionOf, shoppingMessage } from './logic'
import { shoppingClient, useShoppingWrite } from './query'

export function ShoppingError({ error, message }: { error?: CommandError | null; message?: string }) {
  const text = message ?? (error && shoppingMessage(error))
  return text ? <p className="field-error" role="alert">{text}</p> : null
}

export function CollectionField({ value, onChange, options = collections, disabled }: {
  value: Collection; onChange: (collection: Collection) => void; options?: readonly Collection[]; disabled?: boolean
}) {
  return <label className="stacked-field">Collection
    <select value={value} disabled={disabled} onChange={event => {
      const chosen = options.find(option => option === event.target.value)
      if (chosen) onChange(chosen)
    }}>
      {options.map(option => <option key={option} value={option}>{collectionLabels[option]}</option>)}
    </select>
  </label>
}

export function QuickAdd({ collection }: { collection: Collection }) {
  const create = useShoppingWrite(shoppingClient.create)
  const [id, setId] = useState(() => crypto.randomUUID())
  const [name, setName] = useState('')
  return <form className="shopping-quick-add" onSubmit={event => {
    event.preventDefault()
    if (!name.trim() || create.isPending) return
    create.mutate({ id, collection, name }, {
      onSuccess: () => { setName(''); setId(crypto.randomUUID()) },
    })
  }}>
    <div className="quick-add">
      <input aria-label="New item name" placeholder="Add an item…" value={name} maxLength={200}
        onChange={event => setName(event.target.value)} />
      <Button type="submit" disabled={!name.trim() || create.isPending}>{create.isPending ? 'Adding…' : 'Add'}</Button>
    </div>
    <ShoppingError error={create.error} />
  </form>
}

function itemDraft(defaultCurrency: string, item?: ShoppingItem) {
  return {
    name: item?.name ?? '', quantity: String(item?.quantity ?? 1), unit: item?.unit ?? '',
    estimate: item?.estimatedPriceMinor != null && item.currency ? toDecimal(item.estimatedPriceMinor, item.currency) : '',
    currency: item?.currency ?? defaultCurrency, url: item?.url ?? '', category: item?.category ?? '',
    priority: item?.priority == null ? '' : String(item.priority), store: item?.store ?? '', notes: item?.notes ?? '',
  }
}

export function ItemForm({ item, initialCollection, defaultCurrency, onClose, onSaved }: {
  item?: ShoppingItem; initialCollection: Collection; defaultCurrency: string; onClose: () => void
  onSaved?: (item: ShoppingItem) => void
}) {
  const create = useShoppingWrite(shoppingClient.create)
  const edit = useShoppingWrite(shoppingClient.edit)
  const [id] = useState(() => crypto.randomUUID())
  const [collection, setCollection] = useState(initialCollection)
  const [draft, setDraft] = useState(() => itemDraft(defaultCurrency, item))
  const [revision, setRevision] = useState(item?.revision ?? 0)
  const [message, setMessage] = useState<string>()
  const pending = create.isPending || edit.isPending
  const error = create.error ?? edit.error
  const update = (field: keyof typeof draft, value: string) => {
    setMessage(undefined)
    setDraft(previous => ({ ...previous, [field]: value }))
  }
  const submit = (event: FormEvent) => {
    event.preventDefault()
    if (pending) return
    const code = draft.currency.trim().toUpperCase()
    const amount = parsePrice(draft.estimate, code, 0)
    if (draft.estimate.trim() && amount === null) {
      setMessage('Enter a valid estimate and three-letter currency code.')
      return
    }
    const fields = {
      name: draft.name, quantity: Number(draft.quantity), unit: draft.unit, estimatedPriceMinor: amount,
      currency: amount === null ? null : code, url: draft.url.trim() || null, category: draft.category,
      priority: draft.priority ? Number(draft.priority) : null, store: draft.store, notes: draft.notes,
    }
    const saved = (value: ShoppingItem) => { onClose(); onSaved?.(value) }
    if (item) edit.mutate({ ...fields, id: item.id, expectedRevision: revision }, { onSuccess: saved })
    else create.mutate({ ...fields, id, collection }, { onSuccess: result => saved(result.item) })
  }
  return <Dialog title={item ? 'Edit shopping item' : 'Add shopping item'} onClose={() => { if (!pending) onClose() }}>
    <form className="shopping-form" onSubmit={submit}>
      <fieldset disabled={pending}>
        {!item && <CollectionField value={collection} onChange={setCollection} />}
        <label className="stacked-field">Item name<input autoFocus required maxLength={200} value={draft.name} onChange={event => update('name', event.target.value)} /></label>
        <div className="shopping-field-pair">
          <label className="stacked-field">Quantity<input type="number" min={1} max={9999} step={1} required value={draft.quantity} onChange={event => update('quantity', event.target.value)} /></label>
          <label className="stacked-field">Unit<input maxLength={20} value={draft.unit} onChange={event => update('unit', event.target.value)} /></label>
        </div>
        <div className="shopping-field-pair">
          <label className="stacked-field">Estimated price<input inputMode="decimal" value={draft.estimate} onChange={event => update('estimate', event.target.value)} /></label>
          <label className="stacked-field">Currency<input maxLength={3} value={draft.currency} onChange={event => update('currency', event.target.value)} /></label>
        </div>
        <label className="stacked-field">Product URL<input type="url" maxLength={2048} value={draft.url} onChange={event => update('url', event.target.value)} /></label>
        <div className="shopping-field-pair">
          <label className="stacked-field">Category<input maxLength={80} value={draft.category} onChange={event => update('category', event.target.value)} /></label>
          <label className="stacked-field">Store<input maxLength={120} value={draft.store} onChange={event => update('store', event.target.value)} /></label>
        </div>
        <label className="stacked-field">Priority<select value={draft.priority} onChange={event => update('priority', event.target.value)}>
          <option value="">None</option><option value="1">Low</option><option value="2">Medium</option><option value="3">High</option>
        </select></label>
        <label className="stacked-field">Notes<textarea maxLength={2000} value={draft.notes} onChange={event => update('notes', event.target.value)} /></label>
      </fieldset>
      <ShoppingError error={error} message={message} />
      <div className="form-actions">
        {item && error?.code === 'conflict' && <Button onClick={() => {
          setDraft(itemDraft(defaultCurrency, item)); setRevision(item.revision); edit.reset()
        }}>Reload saved values</Button>}
        <Button disabled={pending} onClick={onClose}>Cancel</Button>
        <Button type="submit" className="primary" disabled={pending || !draft.name.trim()}>{pending ? 'Saving…' : item ? 'Save changes' : 'Add item'}</Button>
      </div>
    </form>
  </Dialog>
}

type PurchaseProps = {
  item: ShoppingItem; defaultCurrency: string; categories: ShoppingOverview['expenseCategories']; onClose: () => void
}

function ExpenseStep({ item, defaultCurrency, categories, onClose }: PurchaseProps) {
  const expense = useShoppingWrite(shoppingClient.expense)
  const purchase = item.purchase
  const currency = purchase?.currency ?? item.currency ?? defaultCurrency
  const initialAmount = purchase?.actualPriceMinor ?? item.estimatedPriceMinor
  const [price, setPrice] = useState(initialAmount === null ? '' : toDecimal(initialAmount, currency))
  const [codeInput, setCodeInput] = useState(currency)
  const [category, setCategory] = useState('')
  const [transactionId] = useState(() => crypto.randomUUID())
  const [message, setMessage] = useState<string>()
  const code = codeInput.trim().toUpperCase()
  const submit = (event: FormEvent) => {
    event.preventDefault()
    if (expense.isPending) return
    const amountMinor = parsePrice(price, code, 1)
    if (amountMinor === null) {
      setMessage('Enter a positive expense amount and three-letter currency code.')
      return
    }
    expense.mutate({
      itemId: item.id, expectedRevision: item.revision, transactionId, amountMinor, currency: code,
      ...(category ? { categoryId: category } : {}),
    }, { onSuccess: onClose })
  }
  return <Dialog title="Record a shopping expense" onClose={() => { if (!expense.isPending) onClose() }}>
    <p>{item.name} was marked purchased on {item.purchasedDate}.</p>
    {item.expenseTransactionId
      ? <><p>An expense is already linked to this item.</p><Button onClick={onClose}>Done</Button></>
      : <form className="shopping-form" onSubmit={submit}>
        <fieldset disabled={expense.isPending}>
          <div className="shopping-field-pair">
            <label className="stacked-field">Expense amount<input inputMode="decimal" required value={price} onChange={event => {
              setPrice(event.target.value); setMessage(undefined)
            }} /></label>
            <label className="stacked-field">Currency<input maxLength={3} required value={codeInput} onChange={event => {
              setCodeInput(event.target.value); setMessage(undefined)
            }} /></label>
          </div>
          <label className="stacked-field">Expense category
            <select value={category} onChange={event => setCategory(event.target.value)}>
              <option value="">Uncategorized</option>
              {categories.map(entry => <option key={entry.id} value={entry.id}>{entry.name}</option>)}
            </select>
          </label>
        </fieldset>
        <ShoppingError error={expense.error} message={message} />
        <div className="form-actions">
          <Button disabled={expense.isPending} onClick={onClose}>Done</Button>
          <Button type="submit" className="primary" disabled={expense.isPending}>{expense.isPending ? 'Recording…' : 'Record expense'}</Button>
        </div>
      </form>}
  </Dialog>
}

export function PurchaseDialog({ item, defaultCurrency, categories, onClose }: PurchaseProps) {
  const mark = useShoppingWrite(shoppingClient.purchase)
  const [date, setDate] = useState(localDate)
  const [price, setPrice] = useState('')
  const [currency, setCurrency] = useState(item.currency ?? defaultCurrency)
  const [purchaseId] = useState(() => crypto.randomUUID())
  const [alreadyMarked, setAlreadyMarked] = useState<ShoppingItem>()
  const [message, setMessage] = useState<string>()
  const purchased = alreadyMarked ?? (item.status === 'purchased' ? item : undefined)
  if (purchased) return <ExpenseStep key="expense" item={purchased} defaultCurrency={defaultCurrency} categories={categories} onClose={onClose} />

  const submit = (event: FormEvent) => {
    event.preventDefault()
    if (mark.isPending) return
    const code = currency.trim().toUpperCase()
    const actual = parsePrice(price, code, 0)
    if (price.trim() && actual === null) {
      setMessage('Enter a valid price and three-letter currency code.')
      return
    }
    mark.mutate({ ...revisionOf(item), purchaseId, purchasedDate: date,
      ...(actual === null ? {} : { actualPriceMinor: actual, currency: code }),
    }, { onSuccess: setAlreadyMarked })
  }
  return <Dialog key="purchase" title="Mark purchased" onClose={() => { if (!mark.isPending) onClose() }}>
    <p>{item.name}</p>
    <form className="shopping-form" onSubmit={submit}>
      <fieldset disabled={mark.isPending}>
        <label className="stacked-field">Date purchased<input type="date" required autoFocus value={date} onChange={event => setDate(event.target.value)} /></label>
        <div className="shopping-field-pair">
          <label className="stacked-field">Actual price (optional)<input inputMode="decimal" value={price} onChange={event => {
            setPrice(event.target.value); setMessage(undefined)
          }} /></label>
          <label className="stacked-field">Currency<input maxLength={3} value={currency} onChange={event => {
            setCurrency(event.target.value); setMessage(undefined)
          }} /></label>
        </div>
      </fieldset>
      <ShoppingError error={mark.error} message={message} />
      <div className="form-actions">
        <Button disabled={mark.isPending} onClick={onClose}>Cancel</Button>
        <Button type="submit" className="primary" disabled={mark.isPending}>{mark.isPending ? 'Saving…' : 'Mark purchased'}</Button>
      </div>
    </form>
  </Dialog>
}
