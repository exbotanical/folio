import { describe, expect, it } from 'vitest'

import {
  assembleRevision,
  revisionForm,
} from '../../../../src/manager/components/work/revision'
import { FIELDS, revision } from '../../../support/data'

const FORM_KEYS = ['treatise', 'novel']

describe('revisionForm', () => {
  it('heads each edition and item and round-trips an unchanged revision', () => {
    const stored = revision()
    const form = revisionForm(stored, FIELDS)
    const { revision: assembled, problems } = assembleRevision(form, FIELDS, FORM_KEYS)
    expect({
      headings: form.editions.flatMap(edition => [
        edition.heading,
        ...edition.items.map(item => item.heading),
      ]),
      problems,
      condition: assembled.editions[0]?.items?.[1]?.item.fields,
      title: assembled.editions[0]?.edition.title_proper,
    }).toEqual({
      headings: ['Edition: The Decline of the West', 'File b7q2', 'Physical copy k3m9'],
      problems: [],
      condition: { condition: 'fine' },
      title: 'The Decline of the West',
    })
  })

  it('names the edition or item of each problem', () => {
    const form = revisionForm(revision(), FIELDS)
    form.work.draft.preferred_title = ''
    const [edition] = form.editions
    if (!edition) {
      throw new Error('the revision has no edition')
    }
    edition.form.year = 'soon'
    const copy = edition.items[1]
    if (copy) {
      copy.form.fields = { ...copy.form.fields, signed: { text: 'maybe', currency: '' } }
    }
    expect(assembleRevision(form, FIELDS, FORM_KEYS).problems).toEqual([
      'The work has no preferred title.',
      'Edition: The Decline of the West: The year is not a whole number.',
      'Physical copy k3m9: The item field signed: Choose yes or no.',
    ])
  })
})
