import { mount } from '@vue/test-utils'
import { describe, expect, it } from 'vitest'

import FilterBar from '../../../../src/manager/components/library/FilterBar.vue'
import { FIELDS, FORMS, GENRES, LOCATIONS } from '../../../support/data'

import type { Filters } from '../../../../src/lib/library/shelf'

function bar(filters: Filters = {}, fieldEntries = FIELDS) {
  return mount(FilterBar, {
    props: {
      filters,
      subjects: GENRES.subjects,
      forms: FORMS.vocabulary,
      locations: LOCATIONS,
      fieldEntries,
    },
  })
}

describe('FilterBar', () => {
  it.each<[string, string, Filters]>([
    ['#filter-subject', 'history', { q: 'x', subject: 'history' }],
    ['#filter-form', 'novel', { q: 'x', form: 'novel' }],
    ['#filter-contributor', ' Atkinson ', { q: 'x', contributor: 'Atkinson' }],
    ['#filter-language', 'ger', { q: 'x', language: 'ger' }],
    ['#filter-year-from', '1900', { q: 'x', year_from: 1900 }],
    ['#filter-year-to', 'late', { q: 'x' }],
    ['#filter-holding', 'physical', { q: 'x', holding: 'physical' }],
    ['#filter-holding', 'audiobook', { q: 'x', holding: 'audiobook' }],
    ['#filter-location', '2', { q: 'x', location: 2 }],
    ['#filter-condition', 'good', { q: 'x', condition: 'good' }],
    ['#filter-loan', 'false', { q: 'x', on_loan: false }],
    ['#filter-form-evidence', 'true', { q: 'x', form_unverified: true }],
    ['#filter-form-evidence', '', { q: 'x' }],
    ['#filter-reading', 'not_read', { q: 'x', reading: 'not_read' }],
    ['#filter-reading', '', { q: 'x' }],
  ])('sets %s to %j', async (control, value, expected) => {
    const wrapper = bar({ q: 'x' })
    await wrapper.get(control).setValue(value)
    expect(wrapper.emitted('update')).toEqual([[expected]])
  })

  it('lists the locations in tree order and clears every filter', async () => {
    const wrapper = bar({ subject: 'history', on_loan: true })
    const shelves = wrapper
      .findAll('#filter-location option')
      .map(option => option.element.textContent.replaceAll(/^[\n ]+|[\n ]+$/g, ''))
    await wrapper.get('.clear button').trigger('click')
    expect([shelves, wrapper.emitted('update')]).toEqual([
      ['Any', 'Study', '\u{A0}\u{A0}Shelf A'],
      [[{}]],
    ])
  })

  it('offers no condition filter without an enabled condition field', () => {
    const wrapper = bar(
      {},
      FIELDS.filter(entry => entry.name !== 'condition'),
    )
    expect(wrapper.find('#filter-condition').exists()).toBe(false)
  })
})
