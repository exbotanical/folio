import { mount } from '@vue/test-utils'
import { describe, expect, it } from 'vitest'
import { reactive } from 'vue'

import { draftForm } from '../../../../src/manager/components/review/draft'
import DraftEditor from '../../../../src/manager/components/review/DraftEditor.vue'
import { draft, FIELDS, FORMS, GENRES } from '../../../support/data'

import type { DraftForm } from '../../../../src/manager/components/review/draft'

function editor() {
  const wrapper = mount(DraftEditor, {
    props: {
      'modelValue': reactive(draftForm(draft('physical'), FIELDS)),
      'fieldEntries': FIELDS,
      'subjects': GENRES.subjects,
      'forms': FORMS.vocabulary,
      'onUpdate:modelValue': async (value: DraftForm) =>
        wrapper.setProps({ modelValue: value }),
    },
  })
  return wrapper
}

function form(wrapper: ReturnType<typeof editor>): DraftForm {
  return wrapper.props('modelValue')
}

describe('DraftEditor', () => {
  it('edits the work type, the form, and the subjects', async () => {
    const wrapper = editor()
    await wrapper.get('#work-type').setValue('anthology')
    await wrapper.get('#work-form').setValue('novel')
    await wrapper.get('#subject-philosophy').setValue(true)
    await wrapper.get('#subject-philosophy').setValue(false)
    await wrapper.get('#subject-history').setValue(true)
    await wrapper.get('#work-form').setValue('')
    const value = form(wrapper)
    expect([
      value.work.draft.work_type,
      value.work.draft.form,
      value.work.subjects,
    ]).toEqual(['anthology', null, ['history']])
  })

  it('adds, edits, and removes identifiers and classifications', async () => {
    const wrapper = editor()
    const [identifiers, classifications] = wrapper.findAll('.scheme-values')
    await identifiers?.findAll('button').at(-1)?.trigger('click')
    await wrapper.get('#edition-identifier-1-scheme').setValue('oclc')
    await wrapper.get('#edition-identifier-1-value').setValue('23823441')
    await classifications?.findAll('button').at(-1)?.trigger('click')
    await wrapper.get('#edition-classification-1-scheme').setValue('ddc')
    await wrapper.get('#edition-classification-1-value').setValue('901')
    await wrapper
      .findAll('.scheme-values')[1]
      ?.findAll('.row button')[0]
      ?.trigger('click')
    const value = form(wrapper)
    expect([value.edition.identifiers, value.edition.classifications]).toEqual([
      [
        { scheme: 'isbn13', value: '9780195066340' },
        { scheme: 'oclc', value: '23823441' },
      ],
      [{ scheme: 'ddc', value: '901', source: null }],
    ])
  })

  it('shows the fields of each level and the copy fields of a physical item', () => {
    const wrapper = editor()
    expect([
      wrapper.find('#work-field-reading').exists(),
      wrapper.find('#edition-field-rating').exists(),
      wrapper.find('#item-field-condition').exists(),
      wrapper.get('#item-heading').text(),
    ]).toEqual([true, true, true, 'Physical copy'])
  })
})
