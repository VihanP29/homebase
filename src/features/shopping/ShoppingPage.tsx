import { useState } from 'react'
import { href, navigate, useLocation } from '../../app/routes'
import { Button, Card, ErrorNotice } from '../../components/ui'
import { formatMoney } from '../../lib/money'
import { openExternal } from '../../lib/native'
import { collections, isCollection, type Collection, type ShoppingItem, type ShoppingOverview } from './contracts'
import { CollectionField, ItemForm, PurchaseDialog, QuickAdd, ShoppingError } from './forms'
import { collectionLabels, discretionary, itemRoute, moveOrder, revisionOf } from './logic'
import { shoppingClient, useShopping, useShoppingWrite } from './query'
import './shopping.css'

function LinkPreview({ url }: { url: string }) {
  const [failed, setFailed] = useState(false)
  let host = url
  try { host = new URL(url).hostname } catch { /* The native opener validates the URL. */ }
  return <span className="shopping-link">
    <Button aria-label={`Open product link at ${host}`} title={host} onClick={() => {
      setFailed(false)
      void openExternal(url).catch(() => setFailed(true))
    }}>↗</Button>
    {failed && <span className="field-error" role="alert">Couldn’t open the link.</span>}
  </span>
}

function Summary({ item }: { item: ShoppingItem }) {
  const price = item.purchase?.actualPriceMinor ?? item.estimatedPriceMinor
  const currency = item.purchase?.currency ?? item.currency
  return <div className="shopping-summary">
    <a href={href('shopping', itemRoute(item.id))}>{item.name}</a>
    <span className="muted small">
      {[
        [item.quantity, item.unit].filter(Boolean).join(' '),
        item.store,
        price !== null && currency ? `${item.purchase?.actualPriceMinor != null ? '' : 'Est. '}${formatMoney(price, currency)}` : '',
        item.purchasedDate,
      ].filter(Boolean).join(' · ')}
    </span>
  </div>
}

function ItemDetails({ item, onEdit, onPurchase, onClose }: {
  item: ShoppingItem; onEdit: () => void; onPurchase: () => void; onClose: () => void
}) {
  const archive = useShoppingWrite(shoppingClient.archive)
  const move = useShoppingWrite(shoppingClient.move)
  const status = useShoppingWrite(shoppingClient.status)
  const rediscover = useShoppingWrite(shoppingClient.rediscover)
  const pending = archive.isPending || move.isPending || status.isPending || rediscover.isPending
  const archived = item.archivedAt !== null
  const key = revisionOf(item)
  return <aside className="card shopping-details" aria-label="Shopping item details">
    <div className="widget-header"><h2>{item.name}</h2><Button onClick={onClose}>Close</Button></div>
    <p className="muted small">{collectionLabels[item.collection]} · {archived ? 'Archived' : item.status}</p>
    <dl className="shopping-facts">
      <div><dt>Quantity</dt><dd>{item.quantity} {item.unit}</dd></div>
      {item.category && <div><dt>Category</dt><dd>{item.category}</dd></div>}
      {item.priority && <div><dt>Priority</dt><dd>{['Low', 'Medium', 'High'][item.priority - 1]}</dd></div>}
      {item.store && <div><dt>Store</dt><dd>{item.store}</dd></div>}
      {item.estimatedPriceMinor !== null && item.currency && <div><dt>Estimate</dt><dd>{formatMoney(item.estimatedPriceMinor, item.currency)}</dd></div>}
      {item.purchase?.actualPriceMinor != null && item.purchase.currency && <div><dt>Actual price</dt><dd>{formatMoney(item.purchase.actualPriceMinor, item.purchase.currency)}</dd></div>}
      {item.purchasedDate && <div><dt>Purchased</dt><dd>{item.purchasedDate}</dd></div>}
    </dl>
    {item.notes && <p className="shopping-notes">{item.notes}</p>}
    {item.url && <div className="shopping-product-link"><span>{item.url}</span><LinkPreview url={item.url} /></div>}
    {item.expenseTransactionId && <p className="small"><a href={href('finances', `transaction/${item.expenseTransactionId}`)}>View recorded expense</a></p>}
    {!archived && <>
      <CollectionField value={item.collection} disabled={pending} onChange={collection => {
        move.mutate({ ...key, collection })
      }} />
      <div className="form-actions">
        <Button onClick={onEdit} disabled={pending}>Edit item</Button>
        {item.status === 'needed' && <Button onClick={() => status.mutate({ ...key, status: 'skipped' })} disabled={pending}>Skip</Button>}
        {item.status !== 'purchased' && <Button onClick={onPurchase} disabled={pending}>Mark purchased</Button>}
        {item.status === 'purchased' && !item.expenseTransactionId && <Button onClick={onPurchase} disabled={pending}>Record expense</Button>}
        {item.status !== 'needed' && <Button onClick={() => status.mutate({ ...key, status: 'needed' })} disabled={pending}>Needed again</Button>}
        {item.status === 'purchased' && <Button onClick={() => status.mutate({ ...key, status: 'needed', undoPurchase: true })} disabled={pending}>Undo purchase</Button>}
        {discretionary(item.collection) && item.status === 'needed' && <Button
          onClick={() => rediscover.mutate({ itemId: item.id, expectedRevision: item.revision, action: 'reset' })}
          disabled={pending}>Reset rediscovery</Button>}
      </div>
    </>}
    <Button onClick={() => archive.mutate({ ...key, archived: !archived })} disabled={pending}>{archived ? 'Restore item' : 'Archive item'}</Button>
    <ShoppingError error={archive.error ?? move.error ?? status.error ?? rediscover.error} />
  </aside>
}

function Rediscovery({ data }: { data: ShoppingOverview }) {
  const write = useShoppingWrite(shoppingClient.rediscover)
  if (data.rediscovery.length === 0) return null
  const items = new Map(data.items.map(item => [item.id, item]))
  return <Card className="shopping-card">
    <h2>Wishlist rediscovery</h2>
    <ul className="shopping-rows">
      {data.rediscovery.map(entry => {
        const item = items.get(entry.itemId)
        if (!item) return null
        const change = { itemId: item.id, expectedRevision: item.revision }
        return <li key={item.id} className="shopping-row">
          <div className="shopping-summary">
            <a href={href('shopping', itemRoute(item.id))}>{item.name}</a>
            <span className="muted small">Saved {entry.savedDaysAgo} days ago</span>
          </div>
          <div className="shopping-actions">
            <Button disabled={write.isPending} onClick={() => write.mutate({ ...change, action: 'keep' })}>Keep</Button>
            <Button disabled={write.isPending} onClick={() => write.mutate({ ...change, action: 'snooze', days: 7 })}>Snooze 7 days</Button>
            <Button disabled={write.isPending} onClick={() => write.mutate({ ...change, action: 'dismiss' })}>Dismiss</Button>
          </div>
        </li>
      })}
    </ul>
    <ShoppingError error={write.error} />
  </Card>
}

function PurchaseHistory({ data }: { data: ShoppingOverview }) {
  return <Card className="shopping-card">
    <h2>Purchase history</h2>
    {data.history.length === 0 ? <p className="muted">Items you mark purchased will appear here.</p>
      : <ul className="shopping-rows">{data.history.map(purchase => <li className="shopping-row" key={purchase.id}>
        <div className="shopping-summary">
          <a href={href('shopping', itemRoute(purchase.itemId))}>{purchase.name}</a>
          <span className="muted small">{purchase.purchasedDate} · {collectionLabels[purchase.collection]} · Qty {purchase.quantity}</span>
        </div>
        <span>{purchase.actualPriceMinor !== null && purchase.currency ? formatMoney(purchase.actualPriceMinor, purchase.currency) : ''}</span>
        {purchase.expenseTransactionId && <a className="small" href={href('finances', `transaction/${purchase.expenseTransactionId}`)}>Expense</a>}
      </li>)}</ul>}
  </Card>
}

function CollectionView({ data, collection, onPurchase }: {
  data: ShoppingOverview; collection: Collection; onPurchase: (id: string) => void
}) {
  const reorder = useShoppingWrite(shoppingClient.reorder)
  const items = data.items.filter(item => item.collection === collection)
  const needed = items.filter(item => item.archivedAt === null && item.status === 'needed')
  const purchased = items.filter(item => item.archivedAt === null && item.status === 'purchased')
  const skipped = items.filter(item => item.archivedAt === null && item.status === 'skipped')
  const archived = items.filter(item => item.archivedAt !== null)
  return <div className="shopping-stack">
    <Card className="shopping-card">
      <div className="widget-header"><h2>{collectionLabels[collection]}</h2><span className="muted small">{needed.length} needed</span></div>
      {needed.length === 0 ? <p className="muted">No items needed in this collection.</p>
        : <ul className="shopping-rows">{needed.map((item, index) => <li className="shopping-row" key={item.id}>
          <input type="checkbox" checked={false} aria-label={`Mark ${item.name} purchased`}
            onChange={() => onPurchase(item.id)} />
          <Summary item={item} />
          <div className="shopping-actions">
            {item.url && <LinkPreview url={item.url} />}
            {([-1, 1] as const).map(delta => {
              const label = delta === -1 ? 'up' : 'down'
              return <Button key={delta} aria-label={`Move ${item.name} ${label}`} disabled={reorder.isPending
                || index + delta < 0 || index + delta >= needed.length}
                onClick={() => {
                  const order = moveOrder(needed, item.id, delta)
                  if (order) reorder.mutate({ collection, ...order })
                }}>{delta === -1 ? '↑' : '↓'}</Button>
            })}
          </div>
        </li>)}</ul>}
      <ShoppingError error={reorder.error} />
      <QuickAdd key={collection} collection={collection} />
    </Card>
    {purchased.length > 0 && <Card className="shopping-card">
      <h2>Purchased</h2>
      <ul className="shopping-rows">{purchased.map(item => <li className="shopping-row" key={item.id}>
        <span aria-hidden="true" className="shopping-checked">✓</span><Summary item={item} />
        {item.expenseTransactionId ? <a className="small" href={href('finances', `transaction/${item.expenseTransactionId}`)}>Expense</a>
          : <Button onClick={() => onPurchase(item.id)}>Record expense</Button>}
      </li>)}</ul>
    </Card>}
    {[{ label: 'Skipped', entries: skipped }, { label: 'Archived', entries: archived }].map(({ label, entries }) =>
      entries.length > 0 && <details className="card shopping-card" key={label}>
        <summary>{label} ({entries.length})</summary>
        <ul className="shopping-rows">{entries.map(item => <li className="shopping-row" key={item.id}><Summary item={item} /></li>)}</ul>
      </details>)}
    {discretionary(collection) && <Rediscovery data={data} />}
  </div>
}

export default function ShoppingPage() {
  const query = useShopping()
  const { param } = useLocation()
  const [form, setForm] = useState<'new' | 'edit'>()
  const [purchasing, setPurchasing] = useState<string>()
  const data = query.data
  const selectedId = param?.startsWith('item/') ? param.slice(5) : undefined
  const selected = data?.items.find(item => item.id === selectedId)
  const purchase = data?.items.find(item => item.id === purchasing)
  const collection = selected?.collection ?? (isCollection(param) ? param : 'groceries')
  const history = param === 'purchases'
  const wishlist = discretionary(collection) && !history
  const visibleCollections = collections.filter(candidate => discretionary(candidate) === wishlist)
  return <section aria-labelledby="shopping-title" className="shopping-space">
    <header className="page-heading"><h1 id="shopping-title" tabIndex={-1}>Shopping</h1></header>
    <div className="shopping-toolbar">
      <nav aria-label="Shopping views">
        <a href={href('shopping', 'groceries')} aria-current={!history && !wishlist ? 'page' : undefined}>Lists</a>
        <a href={href('shopping', 'wishlist')} aria-current={wishlist ? 'page' : undefined}>Wishlists</a>
        <a href={href('shopping', 'purchases')} aria-current={history ? 'page' : undefined}>Purchases</a>
      </nav>
      <Button className="primary" disabled={!data} onClick={() => setForm('new')}>+ Item</Button>
    </div>
    {!data && (query.error
      ? <ErrorNotice error={query.error}><Button onClick={() => void query.refetch()}>Retry</Button></ErrorNotice>
      : <p role="status" className="muted">Loading shopping lists…</p>)}
    {data && <>
      {query.error && <ErrorNotice error={query.error}><Button onClick={() => void query.refetch()}>Retry</Button></ErrorNotice>}
      {selectedId && !selected && <p role="status" className="muted">This shopping item could not be found.</p>}
      {history ? <PurchaseHistory data={data} />
        : <div className="shopping-layout">
          <nav aria-label="Shopping collections" className="card shopping-collections">
            <h2>Collections</h2>
            {visibleCollections.map(candidate => <a key={candidate} href={href('shopping', candidate)}
              aria-current={collection === candidate ? 'page' : undefined}>
              <span>{collectionLabels[candidate]}</span>
              <span className="muted">{data.counts.find(count => count.collection === candidate)?.needed ?? 0}</span>
            </a>)}
          </nav>
          <CollectionView data={data} collection={collection} onPurchase={setPurchasing} />
          {selected && <ItemDetails key={selected.id} item={selected} onEdit={() => setForm('edit')}
            onPurchase={() => setPurchasing(selected.id)} onClose={() => navigate('shopping', collection)} />}
        </div>}
      {(form === 'new' || (form === 'edit' && selected)) && <ItemForm item={form === 'edit' ? selected : undefined}
        initialCollection={collection} defaultCurrency={data.defaultCurrency} onClose={() => setForm(undefined)}
        onSaved={item => { if (form === 'new') navigate('shopping', itemRoute(item.id)) }} />}
      {purchase && <PurchaseDialog key={purchase.id} item={purchase} defaultCurrency={data.defaultCurrency}
        categories={data.expenseCategories} onClose={() => setPurchasing(undefined)} />}
    </>}
  </section>
}
