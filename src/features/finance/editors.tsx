import { useState, type FormEvent, type ReactNode } from 'react'
import { Button, ErrorNotice } from '../../components/ui'
import { parseAmount, toDecimal } from '../../lib/money'
import { Dialog } from '../home/Dialog'
import type { Bill, Budget, Category, Contribution, FinanceAction, Kind, Overview, Plan, Savings, Transaction } from './contracts'
import { financeMoney } from './format'
import { useFinanceAction } from './query'

export type Editor =
  | { type: 'transaction'; value?: Transaction }
  | { type: 'budget'; value?: Budget }
  | { type: 'bill'; value?: Bill; subscription?: boolean }
  | { type: 'savings'; value?: Savings }
  | { type: 'plan'; value?: Plan }
  | { type: 'category'; value?: Category }
  | { type: 'contribution'; goal: Savings; value?: Contribution }
  | { type: 'payment'; value: Bill }

const cadences = ['weekly', 'monthly', 'quarterly', 'yearly']
const text = (data: FormData, key: string) => String(data.get(key) ?? '').trim()
const optional = (data: FormData, key: string) => text(data, key) || null

function NamedInput({ label, name, value, max, required = false }: {
  label: string; name: string; value?: string; max: number; required?: boolean
}) {
  return <label>{label}<input name={name} defaultValue={value} maxLength={max} required={required} /></label>
}

function Choice({ name, label, values, initial }: { name: string; label: string; values: string[]; initial?: string }) {
  return <label>{label}<select name={name} defaultValue={initial}>{values.map(value =>
    <option key={value} value={value}>{value[0].toUpperCase() + value.slice(1)}</option>)}</select></label>
}

function CategoryField({ categories, kind, value, budget = false }: {
  categories: Category[]; kind: Kind; value?: string | null; budget?: boolean
}) {
  return <label>Category<select key={kind} name="categoryId" defaultValue={value ?? ''}>
    <option value="">{budget ? 'Whole month' : 'Uncategorized'}</option>
    {categories.filter(category => category.kind === kind && (!category.archivedAt || category.id === value)).map(category =>
      <option key={category.id} value={category.id}>{category.name}{category.archivedAt ? ' (archived)' : ''}</option>)}
  </select></label>
}

function DateField({ label, name, value, month = false, required = false }: {
  label: string; name: string; value?: string | null; month?: boolean; required?: boolean
}) {
  return <label>{label}<input name={name} type={month ? 'month' : 'date'} defaultValue={value ?? ''} required={required} /></label>
}

export function FinanceEditor({ editor, data, onClose }: { editor: Editor; data: Overview; onClose: () => void }) {
  const mutation = useFinanceAction()
  const [id] = useState(() => crypto.randomUUID())
  const [kind, setKind] = useState<Kind>(editor.type === 'transaction' ? editor.value?.kind ?? 'expense' : 'expense')
  const [fieldError, setFieldError] = useState<string>()
  const value = editor.value
  const storedCurrency = editor.type === 'contribution' ? editor.goal.currency
    : value && 'currency' in value ? value.currency : data.settings.defaultCurrency
  const isAmount = editor.type !== 'category' && editor.type !== 'payment'
  const currentAmount = value && ('amountMinor' in value ? value.amountMinor :
    'targetMinor' in value ? value.targetMinor : 'estimatedMinor' in value ? value.estimatedMinor : undefined)
  const currencyLocked = editor.type === 'contribution' || (editor.type === 'budget' && !!editor.value)
    || (editor.type === 'savings' && !!editor.value?.contributions.length)
  const titles: Record<Editor['type'], string> = {
    transaction: 'transaction', budget: 'budget', bill: editor.type === 'bill' && (editor.value?.kind === 'subscription' || editor.subscription) ? 'subscription' : 'bill',
    savings: 'savings goal', plan: 'purchase plan', category: 'category', contribution: 'contribution', payment: 'payment',
  }
  const displayTitle = editor.type === 'payment' ? 'Record payment' : `${value ? 'Edit' : 'Add'} ${titles[editor.type]}`

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    setFieldError(undefined)
    const form = new FormData(event.currentTarget)
    const currency = (currencyLocked ? storedCurrency : text(form, 'currency')).toUpperCase()
    const amount = isAmount ? parseAmount(text(form, 'amount'), currency) : 0
    if (amount === null || (isAmount && (amount === 0 || (amount < 0 && editor.type !== 'contribution')))) {
      setFieldError(editor.type === 'contribution' ? 'Enter a nonzero amount using the currency’s decimal places.' : 'Enter a positive amount using the currency’s decimal places.')
      return
    }
    const revision = value && 'revision' in value ? { expectedRevision: value.revision } : {}
    const identity = { id: value?.id ?? id, ...revision }
    const categoryId = optional(form, 'categoryId')
    const name = text(form, 'name')
    const notes = text(form, 'notes')
    const key = (create: FinanceAction, edit: FinanceAction) => value ? edit : create
    let action: FinanceAction
    let request: object
    switch (editor.type) {
      case 'transaction':
        action = key('create_transaction', 'edit_transaction')
        request = { ...identity, kind, currency, amountMinor: amount, categoryId, notes,
          localDate: text(form, 'localDate'), description: text(form, 'description') }
        break
      case 'budget':
        action = key('create_budget', 'edit_budget')
        request = editor.value ? { ...identity, amountMinor: amount } : { ...identity, amountMinor: amount, currency, categoryId, month: data.month }
        break
      case 'bill':
        action = key('create_bill', 'edit_bill')
        request = { ...identity, name, kind: text(form, 'kind'), amountMinor: amount, currency, categoryId,
          notes, url: optional(form, 'url'), cadence: text(form, 'cadence'), nextDueDate: text(form, 'nextDueDate'),
          ...(editor.value ? { active: form.has('active') } : {}) }
        break
      case 'savings':
        action = 'save_goal'
        request = { ...identity, name, currency, targetMinor: amount, targetDate: optional(form, 'targetDate'), notes }
        break
      case 'plan':
        action = 'save_plan'
        request = { ...identity, name, currency, estimatedMinor: amount, targetMonth: optional(form, 'targetMonth'),
          priority: optional(form, 'priority') ? Number(text(form, 'priority')) : null, status: text(form, 'status'),
          shoppingItemId: optional(form, 'shoppingItemId'), notes }
        break
      case 'category':
        action = key('create_category', 'edit_category')
        request = { ...identity, name, color: optional(form, 'color'), ...(editor.value ? {} : { kind: text(form, 'kind') }) }
        break
      case 'contribution':
        action = key('add_contribution', 'edit_contribution')
        request = { id: value?.id ?? id, goalId: editor.goal.id, expectedRevision: editor.goal.revision,
          amountMinor: amount, localDate: text(form, 'localDate'), note: text(form, 'note') }
        break
      case 'payment':
        action = 'mark_paid'
        request = { billId: editor.value.id, expectedRevision: editor.value.revision, dueDate: editor.value.nextDueDate,
          transactionId: id, paidOn: text(form, 'paidOn') }
        break
    }
    mutation.mutate({ action, request }, { onSuccess: onClose })
  }

  let fields: ReactNode
  switch (editor.type) {
    case 'transaction':
      fields = <>
        <label>Type<select name="kind" value={kind} onChange={event => setKind(event.target.value === 'income' ? 'income' : 'expense')}>
          <option value="expense">Expense</option><option value="income">Income</option>
        </select></label>
        <NamedInput label="Description" name="description" value={editor.value?.description} max={200} />
        <DateField label="Date" name="localDate" value={editor.value?.localDate ?? data.today} required />
        <CategoryField categories={data.categories} kind={kind} value={editor.value?.categoryId} />
      </>
      break
    case 'budget':
      fields = editor.value
        ? <p>{data.categories.find(category => category.id === editor.value?.categoryId)?.name ?? 'Whole month'} · {editor.value.month}</p>
        : <CategoryField categories={data.categories} kind="expense" budget />
      break
    case 'bill':
      fields = <>
        <NamedInput label="Name" name="name" value={editor.value?.name} max={120} required />
        <Choice label="Type" name="kind" values={['bill', 'subscription']} initial={editor.value?.kind ?? (editor.subscription ? 'subscription' : 'bill')} />
        <Choice label="Repeats" name="cadence" values={cadences} initial={editor.value?.cadence ?? 'monthly'} />
        <DateField label="Next due" name="nextDueDate" value={editor.value?.nextDueDate ?? data.today} required />
        <CategoryField categories={data.categories} kind="expense" value={editor.value?.categoryId} />
        <label>Website<input type="url" name="url" defaultValue={editor.value?.url ?? ''} maxLength={2048} /></label>
        {editor.value && <label className="finance-check"><input type="checkbox" name="active" defaultChecked={editor.value.active} /> Active</label>}
      </>
      break
    case 'savings':
      fields = <>
        <NamedInput label="Name" name="name" value={editor.value?.name} max={120} required />
        <DateField label="Target date" name="targetDate" value={editor.value?.targetDate} />
      </>
      break
    case 'plan':
      fields = <>
        <NamedInput label="Name" name="name" value={editor.value?.name} max={200} required />
        <DateField label="Target month" name="targetMonth" value={editor.value?.targetMonth} month />
        <Choice label="Status" name="status" values={['planned', 'purchased', 'dropped']} initial={editor.value?.status} />
        <label>Priority<select name="priority" defaultValue={editor.value?.priority ?? ''}>
          <option value="">None</option><option value="1">High</option><option value="2">Medium</option><option value="3">Low</option>
        </select></label>
        <label>Shopping item<select name="shoppingItemId" defaultValue={editor.value?.shoppingItemId ?? ''}>
          <option value="">None</option>
          {editor.value?.shoppingItemId && !data.shoppingChoices.some(choice => choice.id === editor.value?.shoppingItemId)
            && <option value={editor.value.shoppingItemId}>Previously linked item</option>}
          {data.shoppingChoices.map(choice => <option key={choice.id} value={choice.id}>{choice.name}</option>)}
        </select></label>
      </>
      break
    case 'category':
      fields = <>
        <NamedInput label="Name" name="name" value={editor.value?.name} max={80} required />
        {!editor.value && <Choice label="Type" name="kind" values={['expense', 'income']} />}
        <label>Color <span className="muted">(optional hex)</span><input name="color" placeholder="#528460" defaultValue={editor.value?.color ?? ''}
          pattern="#[0-9a-fA-F]{6}" maxLength={7} /></label>
      </>
      break
    case 'contribution':
      fields = <>
        <p>{editor.goal.name} · enter a negative amount for a withdrawal.</p>
        <DateField label="Date" name="localDate" value={editor.value?.localDate ?? data.today} required />
        <NamedInput label="Note" name="note" value={editor.value?.note} max={200} />
      </>
      break
    case 'payment':
      fields = <>
        <p>{editor.value.name} · {financeMoney(editor.value.amountMinor, editor.value.currency)} · due {editor.value.nextDueDate}</p>
        <p>Recording this payment adds an expense and advances the due date.</p>
        <DateField label="Paid on" name="paidOn" value={data.today} required />
      </>
      break
  }
  return <Dialog title={displayTitle} onClose={() => { if (!mutation.isPending) onClose() }}>
    <form className="finance-form" onSubmit={submit}>
      {fields}
      {isAmount && <>
        {!currencyLocked && <label>Currency<input name="currency" defaultValue={storedCurrency} required pattern="[A-Za-z]{3}" minLength={3} maxLength={3} /></label>}
        <label>{editor.type === 'savings' ? 'Target amount' : editor.type === 'plan' ? 'Estimated cost' : 'Amount'}
          {currencyLocked && ` (${storedCurrency})`}
          <input name="amount" inputMode="decimal" defaultValue={currentAmount === undefined ? '' : toDecimal(currentAmount, storedCurrency)} required />
        </label>
      </>}
      {(['transaction', 'bill', 'savings', 'plan'] as Editor['type'][]).includes(editor.type) &&
        <label className="finance-wide">Notes<textarea name="notes" maxLength={2000} defaultValue={value && 'notes' in value ? value.notes : ''} /></label>}
      {fieldError && <p className="finance-wide" role="alert">{fieldError}</p>}
      {mutation.error && <div className="finance-wide"><ErrorNotice error={mutation.error}>
        {'field' in mutation.error && typeof mutation.error.field === 'string' && <p>Check {mutation.error.field.replace(/[A-Z]/g, letter => ` ${letter.toLowerCase()}`)}.</p>}
      </ErrorNotice></div>}
      <div className="finance-wide form-actions">
        <Button onClick={onClose} disabled={mutation.isPending}>Cancel</Button>
        <Button type="submit" className="primary" disabled={mutation.isPending}>{mutation.isPending ? 'Saving…' : editor.type === 'payment' ? 'Record expense' : 'Save'}</Button>
      </div>
    </form>
  </Dialog>
}
