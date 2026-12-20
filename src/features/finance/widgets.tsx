import { useState, type ReactNode } from 'react'
import { href } from '../../app/routes'
import { Button, ErrorNotice } from '../../components/ui'
import { NumberField, TitleField } from '../../widgets/common'
import { intIn, record, validTitle, type WidgetDefinition, type WidgetSettingsProps } from '../../widgets/registry'
import type { Overview } from './contracts'
import { financeMoney } from './format'
import { categoryName, FinanceRows } from './overview'
import { useFinanceOverview, useFinanceToday } from './query'
import './finance.css'

export type FinanceWidgetConfig = { title: string; limit: number }
type WidgetRow = { id: string; label: ReactNode; value: ReactNode }
type Section = 'overview' | 'budgets' | 'bills' | 'savings' | 'subscriptions'
type FinanceWidgetDefinition = {
  id: string; title: string; description: string; tab: Section; empty: string
  rows: (data: Overview, hide: boolean) => WidgetRow[]
}

export function decodeFinanceWidget(version: number, input: unknown): FinanceWidgetConfig | undefined {
  const value = record(input)
  if (version !== 1 || !value || Object.keys(value).length !== 2 || !validTitle(value.title) || !intIn(value.limit, 1, 20)) return
  return { title: value.title, limit: value.limit }
}

function Settings({ config, onChange }: WidgetSettingsProps<FinanceWidgetConfig>) {
  return <>
    <TitleField value={config.title} onChange={title => onChange({ ...config, title })} />
    <NumberField label="Rows shown" min={1} max={20} value={config.limit} onChange={limit => onChange({ ...config, limit })} />
  </>
}

export const financeWidgetSpecs: FinanceWidgetDefinition[] = [
  {
    id: 'spending-month', title: 'Spending this month', description: 'Monthly expenses by currency',
    tab: 'overview', empty: 'No expenses this month.',
    rows: (data, hide) => data.monthSummary.totals.filter(row => BigInt(row.spendingMinor) > 0n).map(row => ({
      id: row.currency, label: row.currency, value: financeMoney(row.spendingMinor, row.currency, hide),
    })),
  }, {
    id: 'budget-remaining', title: 'Budget remaining', description: 'What is left in this month’s budgets',
    tab: 'budgets', empty: 'No budgets for this month.',
    rows: (data, hide) => data.monthSummary.budgets.map(row => ({
      id: row.budgetId, label: `${categoryName(data, row.categoryId, 'Whole month')} · ${row.currency}`,
      value: financeMoney(row.remainingMinor, row.currency, hide),
    })),
  }, {
    id: 'upcoming-bills', title: 'Upcoming bills', description: 'Bills and renewals over the next 30 days',
    tab: 'bills', empty: 'No bills due in the next 30 days.',
    rows: (data, hide) => data.upcoming.items.map(row => ({
      id: `${row.billId}:${row.dueDate}`,
      label: <><a href={href('finances', `bill/${row.billId}`)}>{row.name}</a> <span className="muted">{row.dueDate}{row.daysUntil < 0 ? ' · overdue' : ''}</span></>,
      value: financeMoney(row.amountMinor, row.currency, hide),
    })),
  }, {
    id: 'savings-progress', title: 'Savings progress', description: 'Progress toward savings goals',
    tab: 'savings', empty: 'No active savings goals.',
    rows: (data, hide) => data.savings.filter(row => row.archivedAt === null).map(row => ({
      id: row.id, label: <>{row.name}{!hide && <progress aria-label={`${row.name} savings progress`} max={100} value={row.percent} />}</>,
      value: hide ? '•••' : `${financeMoney(row.savedMinor, row.currency)} of ${financeMoney(row.targetMinor, row.currency)}`,
    })),
  }, {
    id: 'category-breakdown', title: 'Spending by category', description: 'Monthly expenses by category and currency',
    tab: 'overview', empty: 'No category spending this month.',
    rows: (data, hide) => data.monthSummary.categories.map(row => ({
      id: `${row.currency}:${row.categoryId ?? ''}`, label: `${categoryName(data, row.categoryId)} · ${row.currency}`,
      value: financeMoney(row.amountMinor, row.currency, hide),
    })),
  }, {
    id: 'subscriptions', title: 'Subscriptions', description: 'Monthly cost of active subscriptions',
    tab: 'subscriptions', empty: 'No active subscriptions.',
    rows: (data, hide) => data.subscriptions.map(row => ({
      id: row.currency, label: `${row.count} · ${row.currency}`,
      value: hide ? '•••' : `${financeMoney(row.monthlyMinor, row.currency)} / month`,
    })),
  },
]

export function FinanceWidgetContent({ data, spec, config }: { data: Overview; spec: FinanceWidgetDefinition; config: FinanceWidgetConfig }) {
  const [revealedRevision, setRevealedRevision] = useState<number | null>(null)
  const hide = data.settings.hideAmountsOnHome && revealedRevision !== data.settings.revision
  const rows = spec.rows(data, hide)
  return <div className="finance-widget">
    <div className="finance-toolbar">
      <a className="small" href={href('finances', spec.tab)}>Open {spec.tab === 'overview' ? 'Finances' : spec.tab}</a>
      {data.settings.hideAmountsOnHome && rows.length > 0 && <Button onClick={() =>
        setRevealedRevision(hide ? data.settings.revision : null)}>{hide ? 'Reveal amounts' : 'Hide amounts'}</Button>}
    </div>
    <FinanceRows rows={rows.slice(0, config.limit)} empty={spec.empty} />
  </div>
}

function FinanceWidget({ spec, config }: { spec: FinanceWidgetDefinition; config: FinanceWidgetConfig }) {
  const today = useFinanceToday()
  const query = useFinanceOverview(today.slice(0, 7), today)
  if (query.error) return <ErrorNotice error={query.error}><Button onClick={() => void query.refetch()}>Retry</Button></ErrorNotice>
  if (!query.data) return <p role="status">Loading finance data…</p>
  return <FinanceWidgetContent data={query.data} spec={spec} config={config} />
}

export const financeWidgets: WidgetDefinition<FinanceWidgetConfig>[] = financeWidgetSpecs.map(spec => ({
  id: spec.id, title: spec.title, description: spec.description, category: 'personal', glyph: '¤', workspace: 'finances',
  version: 1, privacy: 'local',
  size: { minColumns: 3, defaultColumns: 4, maxColumns: 8, minRows: 4, defaultRows: 6, maxRows: 16 },
  decode: decodeFinanceWidget, defaultConfig: () => ({ title: spec.title, limit: 5 }),
  View: ({ config }) => <FinanceWidget spec={spec} config={config} />,
  Settings,
}))
