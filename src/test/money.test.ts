import { describe, expect, it } from 'vitest'
import { formatMoney, isCurrency, parseAmount, toDecimal } from '../lib/money'

describe('money', () => {
  it('parses typed amounts into minor units without float drift', () => {
    expect(parseAmount('12', 'USD')).toBe(1200)
    expect(parseAmount('12.5', 'USD')).toBe(1250)
    expect(parseAmount('1,234.56', 'USD')).toBe(123456)
    expect(parseAmount('.99', 'EUR')).toBe(99)
    expect(parseAmount('-3.10', 'USD')).toBe(-310)
    expect(parseAmount('1500', 'JPY')).toBe(1500)
    expect(parseAmount('1.234', 'KWD')).toBe(1234)
    expect((parseAmount('0.1', 'USD') ?? 0) + (parseAmount('0.2', 'USD') ?? 0)).toBe(30)
    for (const bad of ['', '.', '1.234', '12a', '1e3', '--1', '1.5.0']) expect(parseAmount(bad, 'USD')).toBeNull()
    expect(parseAmount('1.5', 'JPY')).toBeNull()
  })

  it('formats and masks amounts', () => {
    expect(toDecimal(123456, 'USD')).toBe('1234.56')
    expect(toDecimal(5, 'USD')).toBe('0.05')
    expect(toDecimal(-310, 'USD')).toBe('-3.10')
    expect(toDecimal(1500, 'JPY')).toBe('1500')
    expect(formatMoney(123456, 'USD', { locale: 'en-US' })).toBe('$1,234.56')
    expect(formatMoney(123456, 'USD', { hidden: true })).toBe('•••')
    expect(isCurrency('USD') && !isCurrency('usd') && !isCurrency('US')).toBe(true)
  })
})
