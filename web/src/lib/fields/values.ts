import type { FieldEntry, FieldTypeName } from '../../api/generated/types.gen'

/** What a person enters for a field: its text, and for a money field the currency code. */
export interface RawField {
  text: string
  currency: string
}

/** A money value in integer minor units of an ISO 4217 currency, as the server stores it. */
export interface Money {
  amount: number
  currency: string
}

export type FieldValue = boolean | Money | number | string

/** A parsed field: its value, `undefined` when it is empty, or why the entry is not valid. */
export type Parsed =
  { ok: false; problem: string } | { ok: true; value: FieldValue | undefined }

const INTEGER = /^-?\d+$/
const DECIMAL = /^-?\d+(?:\.\d+)?$/
const DATE = /^(\d{4})-(\d{2})-(\d{2})$/
const CURRENCY = /^[A-Z]{3}$/

export function emptyRaw(): RawField {
  return { text: '', currency: '' }
}

export function fieldLabel(entry: FieldEntry): string {
  return entry.label ?? entry.name
}

/** The label of an enum value: `near_fine` is `near fine`. */
export function valueLabel(value: string): string {
  return value.replaceAll('_', ' ')
}

// The parser of the non-empty text of each type but money, which has two parts.
const PARSERS: Readonly<
  Record<Exclude<FieldTypeName, 'money'>, (text: string, entry: FieldEntry) => Parsed>
> = {
  text: text => ({ ok: true, value: text }),
  integer: text => {
    const value = Number(text)
    return INTEGER.test(text) && Number.isSafeInteger(value)
      ? { ok: true, value }
      : { ok: false, problem: 'Enter a whole number.' }
  },
  decimal: text =>
    DECIMAL.test(text)
      ? { ok: true, value: Number(text) }
      : { ok: false, problem: 'Enter a number, such as 12.5.' },
  boolean: text =>
    text === 'true' || text === 'false'
      ? { ok: true, value: text === 'true' }
      : { ok: false, problem: 'Choose yes or no.' },
  date: text =>
    isDate(text)
      ? { ok: true, value: text }
      : { ok: false, problem: 'Enter a date as YYYY-MM-DD.' },
  enum: (text, entry) =>
    (entry.values ?? []).includes(text)
      ? { ok: true, value: text }
      : { ok: false, problem: 'Choose one of the listed values.' },
}

/** Parses what a person entered for the field by the field's type. */
export function parseField(entry: FieldEntry, raw: RawField): Parsed {
  const text = raw.text.trim()
  if (entry.type === 'money') {
    return parseMoney(text, raw.currency.trim().toUpperCase())
  }
  return text === '' ? { ok: true, value: undefined } : PARSERS[entry.type](text, entry)
}

/** The text that shows a stored value of the field. */
export function toRaw(entry: FieldEntry, value: unknown): RawField {
  if (entry.type === 'money') {
    return isMoney(value)
      ? {
          text: formatMinorUnits(value.amount, minorDigits(value.currency)),
          currency: value.currency,
        }
      : emptyRaw()
  }
  if (
    typeof value === 'string' ||
    typeof value === 'number' ||
    typeof value === 'boolean'
  ) {
    return { text: String(value), currency: '' }
  }
  return emptyRaw()
}

/** The entries of each field with its stored value, keyed by field name. */
export function rawsOf(
  entries: readonly FieldEntry[],
  values: Readonly<Record<string, unknown>> | undefined,
): Record<string, RawField> {
  return Object.fromEntries(
    entries.map(entry => [entry.name, toRaw(entry, values?.[entry.name])]),
  )
}

/**
 * Parses every field: the values of the non-empty valid ones, keyed by name, and the problem
 * of each invalid one, keyed by name.
 */
export function collectValues(
  entries: readonly FieldEntry[],
  raws: Readonly<Record<string, RawField>>,
): { values: Record<string, FieldValue>; problems: Record<string, string> } {
  const values: Record<string, FieldValue> = {}
  const problems: Record<string, string> = {}
  for (const entry of entries) {
    const parsed = parseField(entry, raws[entry.name] ?? emptyRaw())
    if (!parsed.ok) {
      problems[entry.name] = parsed.problem
    } else if (parsed.value !== undefined) {
      values[entry.name] = parsed.value
    }
  }
  return { values, problems }
}

function parseMoney(amount: string, currency: string): Parsed {
  if (amount === '' && currency === '') {
    return { ok: true, value: undefined }
  }
  if (!CURRENCY.test(currency)) {
    return { ok: false, problem: 'Enter a three-letter currency code, such as USD.' }
  }
  const digits = minorDigits(currency)
  const match = /^(-?)(\d+)(?:\.(\d+))?$/.exec(amount)
  const [, sign = '', whole = '', fraction = ''] = match ?? []
  if (!match || fraction.length > digits) {
    return {
      ok: false,
      problem:
        digits === 0
          ? `Enter a whole amount of ${currency}.`
          : `Enter an amount with at most ${String(digits)} decimal places.`,
    }
  }
  const minor = Number(`${sign}${whole}${fraction.padEnd(digits, '0')}`)
  return { ok: true, value: { amount: minor, currency } }
}

/** The count of decimal places of the currency's minor unit, such as 2 for USD and 0 for JPY. */
function minorDigits(currency: string): number {
  return (
    new Intl.NumberFormat('en', { style: 'currency', currency }).resolvedOptions()
      .maximumFractionDigits ?? 2
  )
}

function formatMinorUnits(amount: number, digits: number): string {
  const sign = amount < 0 ? '-' : ''
  const units = String(Math.abs(amount)).padStart(digits + 1, '0')
  return digits === 0
    ? `${sign}${units}`
    : `${sign}${units.slice(0, -digits)}.${units.slice(-digits)}`
}

function isMoney(value: unknown): value is Money {
  return (
    typeof value === 'object' &&
    value !== null &&
    'amount' in value &&
    typeof value.amount === 'number' &&
    'currency' in value &&
    typeof value.currency === 'string' &&
    CURRENCY.test(value.currency)
  )
}

function isDate(text: string): boolean {
  const match = DATE.exec(text)
  if (!match) {
    return false
  }
  const [, year, month, day] = match.map(Number)
  const date = new Date(Date.UTC(year ?? 0, (month ?? 0) - 1, day ?? 0))
  return (
    date.getUTCFullYear() === year &&
    date.getUTCMonth() + 1 === month &&
    date.getUTCDate() === day
  )
}
