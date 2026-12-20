import { renderToStaticMarkup } from 'react-dom/server'
import { describe, expect, it } from 'vitest'
import fixture from '../../contracts/fixtures/finance.json'
import type { Overview } from '../features/finance/contracts'
import { adjacentMonth, financeMoney, monthEnd, percentage } from '../features/finance/format'
import { FinanceOverview } from '../features/finance/overview'
import { decodeFinanceWidget, FinanceWidgetContent, financeWidgets, financeWidgetSpecs } from '../features/finance/widgets'

const data: Overview = {
  month: fixture.month, today: fixture.today, settings: fixture.settings, transactions: [fixture.expense as Overview['transactions'][number]],
  categories: [], transactionsTruncated: false, budgets: [], bills: [], plans: [], shoppingChoices: [],
  monthSummary: fixture.monthSummary, weekSummary: fixture.monthSummary,
  upcoming: {
    to: '2027-02-14',
    items: [{ billId: 'monthly', name: 'Internet', kind: 'bill', dueDate: '2027-01-20',
      daysUntil: 5, payable: true, amountMinor: 1450, currency: 'USD' }],
    totals: [{ currency: 'USD', amountMinor: '1450' }],
  },
  subscriptions: [{ currency: 'USD', count: 1, monthlyMinor: '900', yearlyMinor: '10800' }],
  savings: [{ id: 'goal', name: 'Savings', currency: 'USD', savedMinor: '500', targetMinor: 1000, percent: 50,
    targetDate: null, notes: '', reachedAt: null, archivedAt: null, revision: 1, contributions: [] }],
}

describe('finance displays', () => {
  it('preserves exact amounts beyond the safe integer range and masks currency amounts', () => {
    const rendered = financeMoney('10000000000000001', 'USD')
    expect(rendered.endsWith('.01 USD')).toBe(true)
    expect(financeMoney('99999999999999999', 'USD', true)).toBe('•••')
    expect(percentage('250000000000000000', '300000000000000000')).toBe(83)
    expect(percentage('-25', '100')).toBe(0)
  })

  it('moves across year boundaries and exports the selected month through its last day', () => {
    expect(adjacentMonth('2027-01', -1)).toBe('2026-12')
    expect(monthEnd('2028-02')).toBe('2028-02-29')
  })

  it('renders the overview summaries, budget and upcoming bill', () => {
    const page = renderToStaticMarkup(<FinanceOverview data={data} />)
    expect(page).toContain('Spending by category')
    expect(page).toContain('Upcoming bills')
    expect(page).toContain('Internet')
    expect(page).toContain(financeMoney('24970', 'USD'))
    expect(page).toContain(financeMoney('1500', 'JPY'))
    expect(page).toContain('This week')
  })

  it('round trips all six widget configs and rejects unsupported values', () => {
    expect(financeWidgets.map(widget => widget.id)).toEqual([
      'spending-month', 'budget-remaining', 'upcoming-bills', 'savings-progress', 'category-breakdown', 'subscriptions',
    ])
    for (const widget of financeWidgets) {
      const config = widget.defaultConfig()
      expect(widget.decode(widget.version, JSON.parse(JSON.stringify(config)))).toEqual(config)
      expect(widget.decode(2, config)).toBeUndefined()
    }
    expect(decodeFinanceWidget(1, { title: 'Bills', limit: 0 })).toBeUndefined()
    expect(decodeFinanceWidget(1, { title: 'Bills', limit: 5, amount: 49 })).toBeUndefined()
  })

  it('masks every Home widget and omits the savings progress ratio until reveal', () => {
    for (const spec of financeWidgetSpecs) {
      const config = { title: spec.title, limit: 5 }
      const masked = renderToStaticMarkup(<FinanceWidgetContent config={config} data={data} spec={spec} />)
      expect(masked).toContain('•••')
      expect(masked).toContain('Reveal amounts')
      expect(masked).not.toContain('<progress')
      const visible = renderToStaticMarkup(<FinanceWidgetContent config={config} spec={spec}
        data={{ ...data, settings: { ...data.settings, hideAmountsOnHome: false } }} />)
      expect(visible).not.toContain('•••')
      expect(visible).not.toContain('Reveal amounts')
      if (spec.id === 'savings-progress') expect(visible).toContain('<progress')
    }
  })
})
