import { mount } from '@vue/test-utils'
import { describe, expect, it } from 'vitest'

import RuleSummary from '../../../../src/manager/components/review/RuleSummary.vue'
import { entry, FORMS } from '../../../support/data'

import type { Proposal } from '../../../../src/api/generated/types.gen'

function proposal(change: Partial<Proposal>): Proposal {
  const base = entry().proposal
  if (!base) {
    throw new Error('the fixture entry has no proposal')
  }
  return { ...base, ...change }
}

describe('RuleSummary', () => {
  it('lists the missing values and the rules with their evidence', () => {
    const wrapper = mount(RuleSummary, {
      props: {
        forms: FORMS.vocabulary,
        proposal: proposal({
          missing: ['creator', 'subject'],
          rules: {
            form: {
              key: 'novel',
              source: 'rule',
              evidence: { scheme: 'lcgft', value: 'Novels', source: 'loc' },
            },
            subjects: [
              {
                key: 'philosophy',
                label: 'Philosophy',
                source: 'rule',
                evidence: { scheme: 'lcc', value: 'B2430 .N4', source: 'loc' },
              },
            ],
            is_translation: true,
          },
        }),
      },
    })
    expect({
      missing: wrapper.get('[data-test="missing"]').text(),
      form: wrapper.get('[data-test="rule-form"]').text(),
      subjects: wrapper.get('[data-test="rule-subjects"]').text(),
      translation: wrapper.get('[data-test="rule-translation"]').text(),
    }).toEqual({
      missing:
        'Automatic intake does not file this entry. It needs an author, compiler, or editor and a subject.',
      form: 'Novel · from the LCGFT term “Novels” (Library of Congress)',
      subjects: 'Philosophy · from the LCC class “B2430 .N4” (Library of Congress)',
      translation: 'Yes',
    })
  })

  it('marks an unverified form and shows no missing values for a complete draft', () => {
    const wrapper = mount(RuleSummary, {
      props: {
        forms: FORMS.vocabulary,
        proposal: proposal({
          missing: [],
          rules: {
            form: { key: 'nonfiction', source: 'rule' },
            subjects: [],
            is_translation: false,
          },
        }),
      },
    })
    expect([
      wrapper.find('[data-test="missing"]').exists(),
      wrapper.get('[data-test="rule-form"]').text(),
      wrapper.get('[data-test="rule-subjects"]').text(),
    ]).toEqual([false, 'nonfiction · form unverified', 'None'])
  })
})
