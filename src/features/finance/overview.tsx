import { useState, type ReactNode } from 'react'
import { href } from '../../app/routes'
import { Card } from '../../components/ui'
import type { Overview, Summary } from './contracts'
import { financeMoney, percentage } from './format'

const palette = ['#819874', '#b09bc7', '#8faec0', '#d2ac76', '#c99691', '#a7b58e']

export function categoryName(data: Overview, id: string | null, fallback = 'Uncategorized'): string {
  return data.categories.find(category => category.id === id)?.name ?? fallback
}

export function FinanceRows({ rows, empty }: { rows: { id: string; label: ReactNode; value?: ReactNode }[]; empty: string }) {
  return rows.length ? <ul className="finance-rows">{rows.map(row =>
    <li key={row.id}><span>{row.label}</span>{row.value !== undefined && <strong>{row.value}</strong>}</li>)}</ul>
    : <p className="muted">{empty}</p>
}

export function BudgetProgress({ summary }: { summary: Summary }) {
  return <FinanceRows empty="No budgets set for this period." rows={summary.budgets.filter(row => !row.categoryId).map(row => ({
    id: row.budgetId,
    label: <>{row.month}<progress max={100} value={percentage(row.spentMinor, row.amountMinor)} aria-label={`${row.currency} budget used`} /></>,
    value: <>{financeMoney(row.spentMinor, row.currency)} of {financeMoney(row.amountMinor, row.currency)}<br />
      {financeMoney(row.remainingMinor, row.currency)} remaining</>,
  }))} />
}

export function CategoryChart({ data, summary, currency }: { data: Overview; summary: Summary; currency: string }) {
  const rows = summary.categories.filter(row => row.currency === currency)
    .sort((a, b) => BigInt(a.amountMinor) === BigInt(b.amountMinor) ? 0 : BigInt(a.amountMinor) > BigInt(b.amountMinor) ? -1 : 1)
  if (!rows.length) return <p className="muted">No spending in {currency} for this period.</p>
  const total = rows.reduce((balance, row) => balance + BigInt(row.amountMinor), 0n)
  let edge = 0
  const colors = rows.map((row, index) => {
    const start = edge
    edge = index === rows.length - 1 ? 100 : edge + Number(BigInt(row.amountMinor) * 10_000n / total) / 100
    return `${palette[index % palette.length]} ${start}% ${edge}%`
  })
  return <div className="finance-category-chart">
    <div className="finance-donut" style={{ background: `conic-gradient(${colors.join(',')})` }}>
      <span>{financeMoney(total.toString(), currency)}</span>
    </div>
    <FinanceRows empty="" rows={rows.map((row, index) => ({
      id: row.categoryId ?? 'uncategorized',
      label: <><span className="finance-dot" aria-hidden="true" style={{ background: palette[index % palette.length] }} />
        {categoryName(data, row.categoryId)}</>,
      value: financeMoney(row.amountMinor, row.currency),
    }))} />
  </div>
}

function SpendingTrend({ data, summary, currency, weekly }: { data: Overview; summary: Summary; currency: string; weekly: boolean }) {
  const chunks = new Map<number, bigint>()
  for (const row of summary.dailySpending.filter(row => row.currency === currency)) {
    const day = Number(row.date.slice(-2))
    const key = weekly ? new Date(`${row.date}T12:00:00`).getDay() : Math.floor((day - 1) / 7)
    chunks.set(key, (chunks.get(key) ?? 0n) + BigInt(row.amountMinor))
  }
  if (!chunks.size) return <p className="muted">No spending in {currency} for this period.</p>
  const labels = weekly ? ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'] : ['1–7', '8–14', '15–21', '22–28', '29–31']
  const max = [...chunks.values()].reduce((peak, value) => value > peak ? value : peak, 0n)
  return <ul className="finance-trend" aria-label={weekly ? 'Spending by day' : `Spending by date range in ${data.month}`}>
    {labels.map((label, index) => {
      const amount = (chunks.get(weekly ? (index + 1) % 7 : index) ?? 0n).toString()
      return <li key={label}>
        <span className="finance-trend-value">{financeMoney(amount, currency)}</span>
        <span className="finance-trend-track" aria-hidden="true"><span style={{ height: `${percentage(amount, max.toString())}%` }} /></span>
        <span>{label}</span>
      </li>
    })}
  </ul>
}

export function FinanceOverview({ data }: { data: Overview }) {
  const [weekly, setWeekly] = useState(false)
  const [selected, setSelected] = useState<string>()
  const summary = weekly ? data.weekSummary : data.monthSummary
  const currencies = [...new Set([...summary.totals.map(row => row.currency), ...summary.budgets.map(row => row.currency)])]
  const fallback = currencies.includes(data.settings.defaultCurrency) ? data.settings.defaultCurrency : currencies[0]
  const currency = selected && currencies.includes(selected) ? selected : fallback ?? data.settings.defaultCurrency
  return <>
    <div className="finance-toolbar">
      <div className="finance-actions">
        <button className="button" aria-pressed={!weekly} onClick={() => setWeekly(false)}>Month</button>
        <button className="button" aria-pressed={weekly} onClick={() => setWeekly(true)}>This week</button>
      </div>
      {currencies.length > 1 && <label>Chart currency<select value={currency} onChange={event => setSelected(event.target.value)}>
        {currencies.map(item => <option key={item}>{item}</option>)}
      </select></label>}
    </div>
    <div className="finance-grid">
      <Card><h2>{weekly ? 'This week' : 'Month summary'}</h2>
        <p className="muted">{summary.from} to {summary.to}</p>
        <div className="finance-totals">{summary.totals.length ? summary.totals.map(row => <div key={row.currency}>
          <span className="muted">Spending · {row.currency}</span><strong>{financeMoney(row.spendingMinor, row.currency)}</strong>
          <span>Income {financeMoney(row.incomeMinor, row.currency)}</span><span>Net {financeMoney(row.netMinor, row.currency)}</span>
        </div>) : <p className="muted">No transactions in this period.</p>}</div>
        <h3>Monthly budget balances</h3><BudgetProgress summary={summary} />
      </Card>
      <Card><h2>{weekly ? 'Daily spending' : 'Spending through the month'}</h2><SpendingTrend data={data} summary={summary} currency={currency} weekly={weekly} /></Card>
      <Card><h2>Spending by category</h2><CategoryChart data={data} summary={summary} currency={currency} /></Card>
      <Card><h2>Upcoming bills</h2><FinanceRows empty="No active bills due in the next 30 days." rows={data.upcoming.items.slice(0, 6).map(row => ({
        id: `${row.billId}:${row.dueDate}`, label: <><a href={href('finances', `bill/${row.billId}`)}>{row.name}</a> <span className="muted">{row.dueDate}</span></>,
        value: financeMoney(row.amountMinor, row.currency),
      }))} />
        <FinanceRows empty="" rows={data.upcoming.totals.map(row => ({
          id: row.currency, label: `Total · ${row.currency}`, value: financeMoney(row.amountMinor, row.currency),
        }))} />
      </Card>
    </div>
  </>
}
