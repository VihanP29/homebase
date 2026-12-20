// Shared money rules for M6 (lead-owned, ADR-055). Amounts are integers in the
// currency's minor unit (cents for USD, whole yen for JPY), matching
// `src-tauri/src/money.rs`. Never do arithmetic on floating-point amounts.

const EXPONENTS: Record<string, number> = {
  BHD: 3, CLP: 0, ISK: 0, JOD: 3, JPY: 0, KRW: 0, KWD: 3, OMR: 3, TND: 3, UGX: 0, VND: 0,
}

export const MAX_MINOR = 1_000_000_000_000_000

export function isCurrency(code: string): boolean {
  return /^[A-Z]{3}$/.test(code)
}

export function exponent(code: string): number {
  return EXPONENTS[code] ?? 2
}

/** Parses typed text ("12", "12.5", "1,234.56") into minor units, or null. */
export function parseAmount(text: string, code: string): number | null {
  const cleaned = text.trim().replace(/[,_]/g, '')
  const match = /^(-?)(\d*)(?:\.(\d*))?$/.exec(cleaned)
  if (!match) return null
  const [, sign, whole = '', fraction = ''] = match
  const exp = exponent(code)
  if ((whole === '' && fraction === '') || fraction.length > exp || whole.length > 16) return null
  const minor = Number(whole || '0') * 10 ** exp + Number((fraction + '0'.repeat(exp)).slice(0, exp) || '0')
  if (!Number.isSafeInteger(minor) || minor > MAX_MINOR) return null
  return sign === '-' ? -minor : minor
}

/** Display text such as "$1,234.56"; `hidden` shows a mask instead. */
export function formatMoney(minor: number, code: string, options: { hidden?: boolean; locale?: string } = {}): string {
  if (options.hidden) return '•••'
  const exp = exponent(code)
  try {
    return new Intl.NumberFormat(options.locale, {
      style: 'currency', currency: code, minimumFractionDigits: exp, maximumFractionDigits: exp,
    }).format(minor / 10 ** exp)
  } catch {
    return `${toDecimal(minor, code)} ${code}`
  }
}

/** Plain decimal text, e.g. 123456 USD → "1234.56" (for inputs and CSV). */
export function toDecimal(minor: number, code: string): string {
  const exp = exponent(code)
  if (exp === 0) return String(minor)
  const scale = 10 ** exp
  const abs = Math.abs(minor)
  return `${minor < 0 ? '-' : ''}${Math.floor(abs / scale)}.${String(abs % scale).padStart(exp, '0')}`
}
