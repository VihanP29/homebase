import { useRef, useState } from 'react'
import { href } from '../../app/routes'
import { Button, ErrorNotice } from '../../components/ui'
import { NumberField, TitleField } from '../../widgets/common'
import { intIn, record, validTitle, type WidgetDefinition, type WidgetSettingsProps, type WidgetViewProps } from '../../widgets/registry'
import { localDate } from '../tasks/views'
import { isCollection, type Collection, type ShoppingItem } from './contracts'
import { CollectionField, ShoppingError } from './forms'
import { collectionLabels, itemRoute, revisionOf } from './logic'
import { shoppingClient, useShopping, useShoppingWrite } from './query'

export type ShoppingWidgetConfig = { title: string; collection: Collection; limit: number }

export function decodeShoppingWidget(version: number, input: unknown): ShoppingWidgetConfig | undefined {
  const config = record(input)
  if (version !== 1 || !config || !validTitle(config.title) || !isCollection(config.collection)
    || !intIn(config.limit, 1, 20)) return undefined
  return { title: config.title, collection: config.collection, limit: config.limit }
}

export function ShoppingListWidget({ config }: WidgetViewProps<ShoppingWidgetConfig>) {
  const query = useShopping()
  const purchase = useShoppingWrite(shoppingClient.purchase)
  const operations = useRef(new Map<string, string>())
  const [purchased, setPurchased] = useState('')
  const [pendingItem, setPendingItem] = useState<string>()
  if (!query.data) return query.error
    ? <ErrorNotice error={query.error}><Button onClick={() => void query.refetch()}>Retry</Button></ErrorNotice>
    : <p role="status" className="muted">Loading shopping list…</p>
  const items = query.data.items.filter(item =>
    item.collection === config.collection && item.archivedAt === null && item.status === 'needed')
  const checkOff = (item: ShoppingItem) => {
    if (purchase.isPending) return
    const purchaseId = operations.current.get(item.id) ?? crypto.randomUUID()
    operations.current.set(item.id, purchaseId)
    setPendingItem(item.id)
    setPurchased('')
    purchase.mutate({ ...revisionOf(item), purchaseId, purchasedDate: localDate() }, {
      onSuccess: () => {
        operations.current.delete(item.id)
        setPurchased(`${item.name} marked purchased.`)
      },
      onSettled: () => setPendingItem(undefined),
    })
  }
  return <div>
    {query.error && <ErrorNotice error={query.error}><Button onClick={() => void query.refetch()}>Retry</Button></ErrorNotice>}
    {items.length === 0 ? <p className="muted small">Nothing needed in {collectionLabels[config.collection]}.</p>
      : <ul className="task-list compact" aria-label={`${collectionLabels[config.collection]} shopping list`}>
        {items.slice(0, config.limit).map(item => <li key={item.id} className="check-row">
          <input type="checkbox" checked={pendingItem === item.id} disabled={purchase.isPending}
            aria-label={`Mark ${item.name} purchased`} onChange={() => checkOff(item)} />
          <span><a href={href('shopping', itemRoute(item.id))}>{item.name}</a>{' '}
            <span className="muted small">· {item.quantity}{item.unit && ` ${item.unit}`}</span>
          </span>
        </li>)}
      </ul>}
    {purchase.isPending && <p role="status" className="muted small">Marking purchased…</p>}
    {purchased && <p role="status" className="muted small">{purchased}</p>}
    <ShoppingError error={purchase.error} />
    <a className="small" href={href('shopping', config.collection)}>
      {items.length > config.limit ? `${items.length - config.limit} more in Shopping` : 'Open Shopping'}
    </a>
  </div>
}

function ShoppingListSettings({ config, onChange }: WidgetSettingsProps<ShoppingWidgetConfig>) {
  return <>
    <TitleField value={config.title} onChange={title => onChange({ ...config, title })} />
    <CollectionField value={config.collection} onChange={collection => onChange({ ...config, collection })} />
    <NumberField label="Items shown" value={config.limit} min={1} max={20} onChange={limit => onChange({ ...config, limit })} />
  </>
}

export const shoppingListWidget: WidgetDefinition<ShoppingWidgetConfig> = {
  id: 'shopping-list', title: 'Shopping list', description: 'Check off items in a shopping collection',
  category: 'personal', glyph: '⊞', workspace: 'shopping', version: 1, privacy: 'local',
  size: { minColumns: 3, defaultColumns: 4, maxColumns: 8, minRows: 4, defaultRows: 6, maxRows: 16 },
  decode: decodeShoppingWidget, defaultConfig: () => ({ title: 'Shopping list', collection: 'groceries', limit: 6 }),
  View: ShoppingListWidget, Settings: ShoppingListSettings,
}
