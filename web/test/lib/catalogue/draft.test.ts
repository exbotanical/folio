import { describe, expect, it } from 'vitest'

import { draftProblems } from '../../../src/lib/catalogue/draft'
import { draft } from '../../support/data'

import type { Draft } from '../../../src/api/generated/types.gen'

const FORMS = ['treatise', 'novel']

function changed(change: (value: Draft) => void): Draft {
  const value = draft()
  change(value)
  return value
}

describe('draftProblems', () => {
  it('accepts a draft whose people have roles of their level', () => {
    expect(draftProblems(draft(), FORMS)).toEqual([])
  })

  it.each([
    [
      'an empty preferred title',
      (value: Draft) => {
        value.work.preferred_title = ' '
      },
      1,
    ],
    [
      'an empty edition title',
      (value: Draft) => {
        value.edition.title_proper = ''
      },
      1,
    ],
    [
      'an edition role on the work',
      (value: Draft) => {
        value.work.contributors = [{ name: 'Atkinson', role: 'trl' }]
      },
      1,
    ],
    [
      'a work role on the edition',
      (value: Draft) => {
        value.edition.contributors = [
          { name: 'Spengler', role: 'aut' },
          { name: '', role: 'com' },
        ]
      },
      2,
    ],
    [
      'a contributor without a role',
      (value: Draft) => {
        value.work.contributors = [{ name: 'Spengler', role: null }]
      },
      1,
    ],
    [
      'an unconfigured form',
      (value: Draft) => {
        value.work.form = 'sonnet'
      },
      1,
    ],
  ])('refuses %s', (_, change, count) => {
    expect(draftProblems(changed(change), FORMS)).toHaveLength(count)
  })

  it('accepts a draft without contributor lists or form', () => {
    const value = changed(value => {
      delete value.work.contributors
      delete value.edition.contributors
      value.work.form = 'novel'
    })
    expect(draftProblems(value, FORMS)).toEqual([])
  })
})
