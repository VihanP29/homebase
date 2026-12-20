export type Kind = 'expense' | 'income'
export type BillKind = 'bill' | 'subscription'
export type Cadence = 'weekly' | 'monthly' | 'quarterly' | 'yearly'
export type PlanStatus = 'planned' | 'purchased' | 'dropped'
export type Revision = { id: string; revision: number }
export type Archived = { archivedAt: number | null }
export type Settings = { defaultCurrency: string; hideAmountsOnHome: boolean; revision: number }
export type Category = Revision & Archived & { name: string; kind: Kind; color: string | null }
export type Transaction = Revision & Archived & {
  kind: Kind; amountMinor: number; currency: string; localDate: string; categoryId: string | null
  description: string; notes: string; source: 'manual' | 'csv' | 'shopping' | 'bill'
}
export type Budget = Revision & { month: string; categoryId: string | null; amountMinor: number; currency: string }
export type Payment = { id: string; dueDate: string; paidOn: string; transactionId: string | null }
export type Bill = Revision & Archived & {
  name: string; kind: BillKind; amountMinor: number; currency: string; cadence: Cadence
  nextDueDate: string; categoryId: string | null; url: string | null; notes: string; active: boolean
  monthlyMinor: number; payments: Payment[]
}
export type UpcomingBill = {
  billId: string; name: string; kind: BillKind; amountMinor: number; currency: string; dueDate: string
  daysUntil: number; payable: boolean
}
export type Contribution = { id: string; amountMinor: number; localDate: string; note: string }
export type Savings = Revision & Archived & {
  name: string; targetMinor: number; currency: string; targetDate: string | null; notes: string; savedMinor: string
  percent: number; reachedAt: number | null; contributions: Contribution[]
}
export type Plan = Revision & Archived & {
  name: string; estimatedMinor: number; currency: string; targetMonth: string | null; priority: number | null
  status: PlanStatus; shoppingItemId: string | null; notes: string
}
export type ShoppingChoice = { id: string; name: string }
export type CurrencySummary = { currency: string; spendingMinor: string; incomeMinor: string; netMinor: string }
export type CategorySpending = { currency: string; categoryId: string | null; amountMinor: string }
export type BudgetBalance = { budgetId: string; month: string; currency: string; categoryId: string | null
  amountMinor: number; spentMinor: string; remainingMinor: string }
export type Summary = {
  from: string; to: string; totals: CurrencySummary[]; categories: CategorySpending[]; budgets: BudgetBalance[]
  dailySpending: { date: string; currency: string; amountMinor: string }[]
}
export type Overview = {
  month: string; today: string; settings: Settings; categories: Category[]; transactions: Transaction[]
  transactionsTruncated: boolean; budgets: Budget[]; bills: Bill[]
  upcoming: { items: UpcomingBill[]; totals: { currency: string; amountMinor: string }[]; to: string }
  subscriptions: { currency: string; count: number; monthlyMinor: string; yearlyMinor: string }[]
  savings: Savings[]; plans: Plan[]; shoppingChoices: ShoppingChoice[]; monthSummary: Summary; weekSummary: Summary
}
export const columnNames = ['date', 'amount', 'description', 'currency', 'kind', 'notes'] as const
export type Mapping = Record<typeof columnNames[number], number | null>
export type CsvInput = {
  text: string; mapping: Mapping | null; defaultCurrency: string; direction: 'expense' | 'income' | 'signed'
}
export type ImportCounts = { rowCount: number; importedCount: number; duplicateCount: number; invalidCount: number; changed: boolean }
export type Preview = {
  headers: string[]; mapping: Mapping; mapped: boolean; counts: ImportCounts
  rows: { line: number; values: string[]; status: 'ready' | 'duplicate' | 'invalid' | 'unmapped'; field: string | null }[]
}
export type ExportResult = { text: string; rowCount: number }

export type FinanceAction =
  | 'update_settings' | 'create_category' | 'edit_category' | 'archive_category'
  | 'create_transaction' | 'edit_transaction' | 'archive_transaction' | 'create_budget' | 'edit_budget'
  | 'delete_budget' | 'copy_budgets' | 'create_bill' | 'edit_bill' | 'archive_bill' | 'mark_paid'
  | 'save_goal' | 'archive_goal' | 'add_contribution' | 'edit_contribution' | 'delete_contribution'
  | 'save_plan' | 'archive_plan'
