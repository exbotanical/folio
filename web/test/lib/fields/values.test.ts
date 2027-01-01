import { describe, expect, it } from 'vitest'

import {
  collectValues,
  emptyRaw,
  fieldLabel,
  parseField,
  rawsOf,
  toRaw,
  valueLabel,
} from '../../../src/lib/fields/values'

import type { FieldEntry, FieldTypeName } from '../../../src/api/generated/types.gen'
import type { FieldValue, Parsed } from '../../../src/lib/fields/values'

function field(type: FieldTypeName, values?: string[]): FieldEntry {
  return { name: type, applies_to: 'physical', type, values: values ?? null }
}

const GRADES = field('enum', ['fine', 'near_fine'])

function ok(value: FieldValue | undefined): Parsed {
  return { ok: true, value }
}

const INVALID = { ok: false }

describe('parseField', () => {
  it.each<[FieldEntry, string, string, Parsed | typeof INVALID]>([
    [field('text'), '  Quaritch  ', '', ok('Quaritch')],
    [field('text'), '   ', '', ok(undefined)],
    [field('integer'), '12', '', ok(12)],
    [field('integer'), '-3', '', ok(-3)],
    [field('integer'), '1.5', '', INVALID],
    [field('integer'), '99999999999999999', '', INVALID],
    [field('integer'), '', '', ok(undefined)],
    [field('decimal'), '12.5', '', ok(12.5)],
    [field('decimal'), '12,5', '', INVALID],
    [field('boolean'), 'true', '', ok(true)],
    [field('boolean'), 'false', '', ok(false)],
    [field('boolean'), 'yes', '', INVALID],
    [field('boolean'), '', '', ok(undefined)],
    [field('date'), '2026-12-31', '', ok('2026-12-31')],
    [field('date'), '2026-02-30', '', INVALID],
    [field('date'), '31.12.2026', '', INVALID],
    [GRADES, 'near_fine', '', ok('near_fine')],
    [GRADES, 'mint', '', INVALID],
    [GRADES, '', '', ok(undefined)],
    [field('money'), '12.50', 'usd', ok({ amount: 1250, currency: 'USD' })],
    [field('money'), '12', 'EUR', ok({ amount: 1200, currency: 'EUR' })],
    [field('money'), '1500', 'JPY', ok({ amount: 1500, currency: 'JPY' })],
    [field('money'), '1.5', 'JPY', INVALID],
    [field('money'), '1.234', 'USD', INVALID],
    [field('money'), '-0.05', 'USD', ok({ amount: -5, currency: 'USD' })],
    [field('money'), '12', '', INVALID],
    [field('money'), '', 'USD', INVALID],
    [field('money'), '12', 'US', INVALID],
    [field('money'), '', '', ok(undefined)],
  ])('%o reads %j %j', (entry, text, currency, expected) => {
    const parsed = parseField(entry, { text, currency })
    expect(parsed.ok ? parsed : { ok: parsed.ok }).toEqual(expected)
  })
})

describe('toRaw', () => {
  it.each<[FieldEntry, unknown, string, string]>([
    [field('money'), { amount: 1250, currency: 'USD' }, '12.50', 'USD'],
    [field('money'), { amount: 5, currency: 'USD' }, '0.05', 'USD'],
    [field('money'), { amount: -5, currency: 'USD' }, '-0.05', 'USD'],
    [field('money'), { amount: 1500, currency: 'JPY' }, '1500', 'JPY'],
    [field('money'), { amount: 1500 }, '', ''],
    [field('money'), 'a lot', '', ''],
    [field('integer'), 12, '12', ''],
    [field('boolean'), false, 'false', ''],
    [field('text'), 'Quaritch', 'Quaritch', ''],
    [field('text'), undefined, '', ''],
    [field('text'), { nested: true }, '', ''],
  ])('%o shows %j as %j %j', (entry, value, text, currency) => {
    expect(toRaw(entry, value)).toEqual({ text, currency })
  })

  it.each<[FieldEntry, FieldValue]>([
    [field('money'), { amount: 123_456, currency: 'GBP' }],
    [field('decimal'), 2.75],
    [field('date'), '1926-05-01'],
  ])('%o reads back what it shows', (entry, value) => {
    expect(parseField(entry, toRaw(entry, value))).toEqual(ok(value))
  })
})

describe('collectValues', () => {
  it('keeps the non-empty valid values and the problem of each invalid one', () => {
    const entries = [field('text'), field('integer'), GRADES, field('boolean')]
    const raws = {
      ...rawsOf(entries, { text: 'Quaritch', enum: 'fine' }),
      integer: { text: 'many', currency: '' },
    }
    const collected = collectValues(entries, raws)
    expect({
      values: collected.values,
      invalid: Object.keys(collected.problems),
    }).toEqual({
      values: { text: 'Quaritch', enum: 'fine' },
      invalid: ['integer'],
    })
  })

  it('treats a missing entry as empty', () => {
    expect(collectValues([field('text')], {})).toEqual({ values: {}, problems: {} })
  })
})

describe('labels', () => {
  it('shows a field by its label or its name, and an enum value without underscores', () => {
    expect([
      fieldLabel({ ...GRADES, label: 'Condition' }),
      fieldLabel(GRADES),
      valueLabel('near_fine'),
      emptyRaw(),
    ]).toEqual(['Condition', 'enum', 'near fine', { text: '', currency: '' }])
  })
})
