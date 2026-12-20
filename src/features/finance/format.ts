import { exponent, formatMoney } from '../../lib/money'

/** Aggregate minor units can exceed JavaScript's safe integer range. */
export function financeMoney(minor: string | number, currency: string, hidden = false): string {
  if (hidden) return '•••'
  const scale = exponent(currency)
  const exact = BigInt(minor)
  if (exact >= -1_000_000_000_000_000n && exact <= 1_000_000_000_000_000n) {
    return formatMoney(Number(exact), currency)
  }
  const absolute = (exact < 0n ? -exact : exact).toString().padStart(scale + 1, '0')
  const digits = scale > 0 ? absolute.slice(0, -scale) : absolute
  const fractional = scale > 0 ? '.' + absolute.slice(-scale) : ''
  return `${exact < 0n ? '-' : ''}${new Intl.NumberFormat().format(BigInt(digits))}${fractional} ${currency}`
}

export function todayLocal(date = new Date()): string {
  return `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, '0')}-${String(date.getDate()).padStart(2, '0')}`
}

export function adjacentMonth(month: string, delta: number): string {
  const date = new Date(`${month}-01T12:00:00`)
  date.setMonth(date.getMonth() + delta)
  return todayLocal(date).slice(0, 7)
}

export function monthEnd(month: string): string {
  const date = new Date(`${adjacentMonth(month, 1)}-01T12:00:00`)
  date.setDate(0)
  return todayLocal(date)
}

export function percentage(part: number | string, whole: number | string): number {
  const total = BigInt(whole)
  if (total <= 0n) return 0
  const portion = BigInt(part)
  if (portion <= 0n) return 0
  if (portion >= total) return 100
  return Number(portion * 100n / total)
}
