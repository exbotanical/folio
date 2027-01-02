import { describe, expect, it } from 'vitest'

import {
  evidenceText,
  formReason,
  isUnverified,
  missingText,
} from '../../../src/lib/catalogue/evidence'

import type {
  Classification,
  DraftField,
  Form,
} from '../../../src/api/generated/types.gen'

describe('evidenceText', () => {
  it.each<[Classification, string]>([
    [
      { scheme: 'lcsh', value: 'Ethics', source: 'loc' },
      'LCSH heading “Ethics” (Library of Congress)',
    ],
    [
      { scheme: 'wikidata_genre', value: 'essay', source: 'wikidata' },
      'Wikidata genre “essay” (Wikidata)',
    ],
    [
      { scheme: 'lcc', value: 'HB95', source: 'elsewhere' },
      'LCC class “HB95” (elsewhere)',
    ],
    [{ scheme: 'lcgft', value: 'Essays', source: null }, 'LCGFT term “Essays”'],
  ])('names %o', (evidence, text) => {
    expect(evidenceText(evidence)).toBe(text)
  })
})

describe('formReason', () => {
  it.each<[Form, string, boolean]>([
    [{ key: 'essay', source: 'manual' }, 'chosen by hand', false],
    [
      {
        key: 'essay',
        source: 'rule',
        evidence: { scheme: 'lcgft', value: 'Essays', source: 'loc' },
      },
      'from the LCGFT term “Essays” (Library of Congress)',
      false,
    ],
    [{ key: 'nonfiction', source: 'rule', evidence: null }, 'form unverified', true],
  ])('explains %o', (form, reason, unverified) => {
    expect([formReason(form), isUnverified(form)]).toEqual([reason, unverified])
  })

  it('treats no form as verified', () => {
    expect(isUnverified(null)).toBe(false)
  })
})

describe('missingText', () => {
  it.each<[DraftField[], string]>([
    [['year'], 'It needs a year.'],
    [['creator', 'subject'], 'It needs an author, compiler, or editor and a subject.'],
    [['title', 'year', 'subject'], 'It needs a title, a year and a subject.'],
  ])('lists %o', (fields, text) => {
    expect(missingText(fields)).toBe(text)
  })
})
