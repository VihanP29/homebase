import { useState, type ReactNode } from 'react'
import { href, navigate, useLocation } from '../../app/routes'
import { Button, Card, ErrorNotice } from '../../components/ui'
import { openExternal } from '../../lib/native'
import { ConfirmDialog } from '../home/Dialog'
import type { Archived, FinanceAction, Overview, Revision } from './contracts'
import { ExportFinanceCsv, ImportFinanceCsv } from './CsvDialogs'
import { FinanceEditor, type Editor } from './editors'
import { adjacentMonth, financeMoney } from './format'
import { categoryName, FinanceOverview, FinanceRows } from './overview'
import { useFinanceAction, useFinanceOverview, useFinanceToday, useFinanceTransaction } from './query'
import './finance.css'

const tabs = [
  ['overview', 'Overview'], ['transactions', 'Transactions'], ['budgets', 'Budgets'], ['bills', 'Bills'],
  ['subscriptions', 'Subscriptions'], ['savings', 'Savings'], ['plans', 'Purchase plans'], ['categories', 'Categories'],
] as const
type Tab = typeof tabs[number][0]
type Action = { action: FinanceAction; request: object }
type Removal = Action & { label: string; message: string }

function list<T extends Archived>(items: T[], showArchived: boolean): T[] {
  return items.filter(item => showArchived || item.archivedAt === null)
}

function FinanceList({ children, title, toolbar, empty }: { children: ReactNode[]; title: string; toolbar?: ReactNode; empty: string }) {
  return <Card><div className="finance-toolbar"><h2>{title}</h2>{toolbar}</div>
    {children.length > 0 ? <ul className="finance-records">{children}</ul> : <p className="muted">{empty}</p>}
  </Card>
}

function RecordRow({ title, detail, actions, children }: { title: ReactNode; detail?: ReactNode; actions?: ReactNode; children?: ReactNode }) {
  return <li><div className="finance-record">
    <div><strong>{title}</strong>{detail && <div className="muted">{detail}</div>}</div>
    {actions && <div className="finance-actions">{actions}</div>}
  </div>{children}</li>
}

function RecordActions({ value, onEdit, onArchive, archiveAction, disabled }: {
  value: Revision & Archived; onEdit: () => void; onArchive: (action: Action) => void
  archiveAction: FinanceAction; disabled: boolean
}) {
  return <>
    {value.archivedAt === null && <Button onClick={onEdit}>Edit</Button>}
    <Button disabled={disabled} onClick={() => onArchive({ action: archiveAction, request: {
      id: value.id, expectedRevision: value.revision, archived: value.archivedAt === null,
    } })}>{value.archivedAt === null ? 'Archive' : 'Restore'}</Button>
  </>
}

function FinanceWorkspace({ data, tab, param }: { data: Overview; tab: Tab; param: string | null }) {
  const mutation = useFinanceAction()
  const [editor, setEditor] = useState<Editor>()
  const [csv, setCsv] = useState<'import' | 'export'>()
  const [archived, setArchived] = useState(false)
  const [filter, setFilter] = useState('')
  const [removal, setRemoval] = useState<Removal>()
  const [copyStatus, setCopyStatus] = useState('')
  const [linkError, setLinkError] = useState<string>()
  const selectedTransaction = param?.startsWith('transaction/') ? param.slice('transaction/'.length) : null
  const selectedBill = param?.startsWith('bill/') ? param.slice('bill/'.length) : null
  const transaction = useFinanceTransaction(selectedTransaction)
  const bill = data.bills.find(item => item.id === selectedBill)
  const detail = transaction.data && selectedTransaction ? { type: 'transaction' as const, value: transaction.data }
    : bill ? { type: 'bill' as const, value: bill } : undefined
  const activeEditor = editor ?? (detail?.value.archivedAt === null ? detail : undefined)
  const kind = tab === 'subscriptions' ? 'subscription' : 'bill'
  const onArchive = (action: Action) => mutation.mutate(action)
  const closeEditor = () => {
    setEditor(undefined)
    if (selectedBill || selectedTransaction) navigate('finances', selectedBill ? 'bills' : 'transactions')
  }
  const add = tab === 'budgets' ? { type: 'budget' as const }
    : tab === 'bills' || tab === 'subscriptions' ? { type: 'bill' as const, subscription: tab === 'subscriptions' }
      : tab === 'savings' ? { type: 'savings' as const }
        : tab === 'plans' ? { type: 'plan' as const }
          : tab === 'categories' ? { type: 'category' as const } : { type: 'transaction' as const }
  const archiveToggle = <label className="finance-check"><input type="checkbox" checked={archived} onChange={event => setArchived(event.target.checked)} /> Show archived</label>
  return <>
    <div className="finance-toolbar">
      <nav className="finance-tabs" aria-label="Finance views">
        {tabs.map(([key, label]) => <a key={key} className="button" href={href('finances', key)} aria-current={tab === key ? 'page' : undefined}>{label}</a>)}
      </nav>
      <Button className="primary" onClick={() => setEditor(add)}>+ Add {add.type === 'savings' ? 'goal' : add.type === 'plan' ? 'plan' : add.type === 'bill' && add.subscription ? 'subscription' : add.type}</Button>
    </div>
    {(selectedTransaction || selectedBill) && !activeEditor && (
      transaction.error ? <ErrorNotice error={transaction.error}><Button onClick={() => void transaction.refetch()}>Retry</Button></ErrorNotice>
        : detail ? <p role="status">This {detail.type} is archived. Use Show archived to restore it.</p>
          : selectedBill ? <p role="status">This bill could not be found.</p>
            : <p role="status">Loading transaction…</p>
    )}
    {mutation.error && <ErrorNotice error={mutation.error} />}
    {linkError && <p role="alert">{linkError}</p>}
    {tab === 'overview' && <FinanceOverview data={data} />}
    {tab === 'transactions' && <>
      <FinanceList title="Transactions" empty={filter ? 'No matching transactions.' : 'No transactions for the selected month.'}
        toolbar={<div className="finance-actions"><label>Filter<input type="search" value={filter} onChange={event => setFilter(event.target.value)} /></label>
          {archiveToggle}<Button onClick={() => setCsv('import')}>Import CSV</Button><Button onClick={() => setCsv('export')}>Export CSV</Button></div>}>
        {list(data.transactions, archived).filter(value =>
          [value.description, categoryName(data, value.categoryId), value.kind, value.currency].join(' ').toLowerCase().includes(filter.trim().toLowerCase())
        ).map(value => <RecordRow key={value.id}
          title={value.description || 'Transaction'}
          detail={`${value.localDate} · ${categoryName(data, value.categoryId)} · ${value.kind} · ${value.source}${value.archivedAt ? ' · archived' : ''}`}
          actions={<><strong>{financeMoney(value.amountMinor, value.currency)}</strong>
            <RecordActions value={value} onEdit={() => setEditor({ type: 'transaction', value })} onArchive={onArchive}
              archiveAction="archive_transaction" disabled={mutation.isPending} /></>}>
          {value.notes && <p className="finance-note">{value.notes}</p>}
        </RecordRow>)}
      </FinanceList>
      {data.transactionsTruncated && <p className="muted">Showing the latest 2,000 transactions. Export the month to get every row.</p>}
    </>}
    {tab === 'budgets' && <>
      <FinanceList title="Monthly budgets" empty="Set a budget for the month or a spending category."
        toolbar={<Button disabled={mutation.isPending} onClick={() => {
          setCopyStatus('')
          mutation.mutate({ action: 'copy_budgets', request: { fromMonth: adjacentMonth(data.month, -1), toMonth: data.month } },
            { onSuccess: result => {
              const count = (result as { copied: number }).copied
              setCopyStatus(count ? `Copied ${count} budgets.` : 'No new budgets to copy from the previous month.')
            } })
        }}>Copy previous month</Button>}>
        {data.budgets.map(value => {
          const balance = data.monthSummary.budgets.find(row => row.budgetId === value.id)
          return <RecordRow key={value.id} title={categoryName(data, value.categoryId, 'Whole month')}
            detail={balance && `${financeMoney(balance.spentMinor, value.currency)} spent · ${financeMoney(balance.remainingMinor, value.currency)} remaining`}
            actions={<><strong>{financeMoney(value.amountMinor, value.currency)}</strong><Button onClick={() => setEditor({ type: 'budget', value })}>Edit</Button>
              <Button disabled={mutation.isPending} onClick={() => setRemoval({ action: 'delete_budget',
                request: { id: value.id, expectedRevision: value.revision }, label: 'Delete budget', message: 'Remove this budget from the selected month?' })}>Delete</Button></>} />
        })}
      </FinanceList>
      {copyStatus && <p role="status">{copyStatus}</p>}
    </>}
    {(tab === 'bills' || tab === 'subscriptions') && <>
      {tab === 'subscriptions' && <Card><h2>Active subscriptions</h2>
        <FinanceRows empty="No active subscriptions." rows={data.subscriptions.map(row => ({
          id: row.currency, label: `${row.count} · ${financeMoney(row.yearlyMinor, row.currency)} per year`,
          value: `${financeMoney(row.monthlyMinor, row.currency)} per month`,
        }))} />
      </Card>}
      <FinanceList title={tab === 'bills' ? 'Bills' : 'Subscriptions'} empty={tab === 'bills' ? 'No bills yet.' : 'No subscriptions yet.'} toolbar={archiveToggle}>
        {list(data.bills.filter(value => value.kind === kind), archived).map(value =>
          <RecordRow key={value.id} title={value.name}
            detail={`${value.cadence} · due ${value.nextDueDate}${value.archivedAt ? ' · archived' : value.active ? '' : ' · paused'}`}
            actions={<><strong>{financeMoney(value.amountMinor, value.currency)}</strong>
              {value.active && value.archivedAt === null && <Button onClick={() => setEditor({ type: 'payment', value })}>Mark paid</Button>}
              <RecordActions value={value} onEdit={() => setEditor({ type: 'bill', value })} onArchive={onArchive}
                archiveAction="archive_bill" disabled={mutation.isPending} /></>}>
            {value.notes && <p className="finance-note">{value.notes}</p>}
            {value.url && <Button onClick={() => {
              setLinkError(undefined)
              void openExternal(value.url!).catch(() => setLinkError('Couldn’t open the bill website.'))
            }}>Open website</Button>}
            {value.payments.length > 0 && <details><summary>Recent payments</summary>
              <FinanceRows empty="" rows={value.payments.map(payment => ({
                id: payment.id, label: `Due ${payment.dueDate} · paid ${payment.paidOn}`,
                value: payment.transactionId && <a href={href('finances', `transaction/${payment.transactionId}`)}>Transaction</a>,
              }))} /></details>}
          </RecordRow>)}
      </FinanceList>
    </>}
    {tab === 'savings' && <FinanceList title="Savings goals" empty="No savings goals yet." toolbar={archiveToggle}>
      {list(data.savings, archived).map(value =>
        <RecordRow key={value.id} title={value.name}
          detail={`${financeMoney(value.savedMinor, value.currency)} of ${financeMoney(value.targetMinor, value.currency)}${value.targetDate ? ` · by ${value.targetDate}` : ''}${value.archivedAt ? ' · archived' : ''}`}
          actions={<>{value.archivedAt === null && <Button onClick={() => setEditor({ type: 'contribution', goal: value })}>Add contribution</Button>}
            <RecordActions value={value} onEdit={() => setEditor({ type: 'savings', value })} onArchive={onArchive}
              archiveAction="archive_goal" disabled={mutation.isPending} /></>}>
          <progress max={100} value={value.percent} aria-label={`${value.name} savings progress`} />
          {value.notes && <p className="finance-note">{value.notes}</p>}
          {value.contributions.length > 0 && <details><summary>Contribution history</summary>
            <FinanceRows empty="" rows={value.contributions.map(item => ({
              id: item.id, label: `${item.localDate}${item.note ? ` · ${item.note}` : ''}`,
              value: <div className="finance-actions">{financeMoney(item.amountMinor, value.currency)}{value.archivedAt === null &&
                <><Button onClick={() => setEditor({ type: 'contribution', goal: value, value: item })}>Edit</Button>
                  <Button disabled={mutation.isPending} onClick={() => setRemoval({
                    action: 'delete_contribution', request: { id: item.id, goalId: value.id, expectedRevision: value.revision },
                    label: 'Delete contribution', message: 'Remove this entry from the contribution history and update the saved amount?',
                  })}>Delete</Button></>}</div>,
            }))} /></details>}
        </RecordRow>)}
    </FinanceList>}
    {tab === 'plans' && <FinanceList title="Purchase plans" empty="No purchase plans yet." toolbar={archiveToggle}>
      {list(data.plans, archived).map(value => <RecordRow key={value.id} title={value.name}
        detail={`${value.status}${value.targetMonth ? ` · ${value.targetMonth}` : ''}${value.priority ? ` · ${['', 'high', 'medium', 'low'][value.priority]} priority` : ''}${value.archivedAt ? ' · archived' : ''}`}
        actions={<><strong>{financeMoney(value.estimatedMinor, value.currency)}</strong>
          <RecordActions value={value} onEdit={() => setEditor({ type: 'plan', value })} onArchive={onArchive}
            archiveAction="archive_plan" disabled={mutation.isPending} /></>}>
        {value.shoppingItemId && <a href={href('shopping', `item/${value.shoppingItemId}`)}>
          {data.shoppingChoices.find(choice => choice.id === value.shoppingItemId)?.name ?? 'Linked shopping item'}
        </a>}
        {value.notes && <p className="finance-note">{value.notes}</p>}
      </RecordRow>)}
    </FinanceList>}
    {tab === 'categories' && <FinanceList title="Spending and income categories" empty="No categories yet." toolbar={archiveToggle}>
      {list(data.categories, archived).map(value => <RecordRow key={value.id}
        title={<>{value.color && <span className="finance-dot" style={{ background: value.color }} aria-hidden="true" />}{value.name}</>}
        detail={`${value.kind}${value.archivedAt ? ' · archived' : ''}`}
        actions={<RecordActions value={value} onEdit={() => setEditor({ type: 'category', value })} onArchive={onArchive}
          archiveAction="archive_category" disabled={mutation.isPending} />} />)}
    </FinanceList>}
    {activeEditor && <FinanceEditor key={`${activeEditor.type}/${activeEditor.value?.id ?? 'new'}`} editor={activeEditor} data={data} onClose={closeEditor} />}
    {csv === 'import' && <ImportFinanceCsv currency={data.settings.defaultCurrency} onClose={() => setCsv(undefined)} />}
    {csv === 'export' && <ExportFinanceCsv month={data.month} onClose={() => setCsv(undefined)} />}
    {removal && <ConfirmDialog title={removal.label} message={removal.message} confirm={removal.label} danger
      onClose={() => setRemoval(undefined)} onConfirm={() => { mutation.mutate(removal); setRemoval(undefined) }} />}
  </>
}

export default function FinancesPage() {
  const { param } = useLocation()
  const today = useFinanceToday()
  const [selectedMonth, setSelectedMonth] = useState('')
  const month = selectedMonth || today.slice(0, 7)
  const tab = param?.startsWith('transaction/') ? 'transactions' : param?.startsWith('bill/') ? 'bills'
    : tabs.find(([key]) => key === param)?.[0] ?? 'overview'
  const query = useFinanceOverview(month, today)
  return <section className="finance-page" aria-labelledby="finance-title">
    <header className="finance-toolbar"><h1 id="finance-title">Finances</h1>
      <label>Month<input type="month" value={month} min="0001-01" max="9999-11" onChange={event => setSelectedMonth(event.target.value)} /></label>
    </header>
    {query.data ? <FinanceWorkspace data={query.data} tab={tab} param={param} /> : query.error
      ? <ErrorNotice error={query.error}><Button onClick={() => void query.refetch()}>Retry</Button></ErrorNotice>
      : <p role="status">Loading finances…</p>}
  </section>
}
