import { mount } from '@vue/test-utils'
import { describe, expect, it } from 'vitest'

import FieldEditor from '../../../src/components/fields/FieldEditor.vue'
import FieldList from '../../../src/components/fields/FieldList.vue'
import { emptyRaw } from '../../../src/lib/fields/values'

import type { FieldEntry, FieldTypeName } from '../../../src/api/generated/types.gen'
import type { RawField } from '../../../src/lib/fields/values'

function field(type: FieldTypeName, values?: string[]): FieldEntry {
  return {
    name: type,
    applies_to: 'physical',
    type,
    values: values ?? null,
    label: `The ${type}`,
  }
}

function editor(entry: FieldEntry, modelValue: RawField = emptyRaw()) {
  return mount(FieldEditor, { props: { entry, id: 'f', modelValue } })
}

function updates(wrapper: ReturnType<typeof editor>): unknown[] {
  return (wrapper.emitted('update:modelValue') ?? []).map(([value]: unknown[]) => value)
}

describe('FieldEditor', () => {
  it.each<[FieldTypeName, null | string, string]>([
    ['text', 'text', 'input'],
    ['integer', 'text', 'input'],
    ['decimal', 'text', 'input'],
    ['date', 'date', 'input'],
    ['boolean', null, 'select'],
    ['enum', null, 'select'],
  ])('renders a %s field as a labelled control', (type, inputType, tag) => {
    const wrapper = editor(field(type, ['fine']))
    const control = wrapper.get('#f')
    expect([
      control.element.tagName.toLowerCase(),
      control.attributes('type') ?? null,
      wrapper.get('label[for="f"]').text(),
    ]).toEqual([tag, inputType, `The ${type}`])
  })

  it('emits the typed text', async () => {
    const wrapper = editor(field('integer'))
    await wrapper.get('input').setValue('12')
    expect(updates(wrapper)).toEqual([{ text: '12', currency: '' }])
  })

  it('offers an unset choice and each enum value by its label', async () => {
    const wrapper = editor(field('enum', ['fine', 'near_fine']))
    const options = wrapper
      .findAll('option')
      .map(option => [option.attributes('value'), option.text()])
    await wrapper.get('select').setValue('near_fine')
    expect({ options, updates: updates(wrapper) }).toEqual({
      options: [
        ['', 'Not set'],
        ['fine', 'fine'],
        ['near_fine', 'near fine'],
      ],
      updates: [{ text: 'near_fine', currency: '' }],
    })
  })

  it('offers yes and no for a boolean', () => {
    const labels = editor(field('boolean'))
      .findAll('option')
      .map(option => option.text())
    expect(labels).toEqual(['Not set', 'Yes', 'No'])
  })

  it('edits the amount and the currency of money, upper-casing the currency', async () => {
    const wrapper = editor(field('money'), { text: '12.50', currency: '' })
    await wrapper.get('#f-currency').setValue('usd')
    expect({
      legend: wrapper.get('legend').text(),
      updates: updates(wrapper),
    }).toEqual({ legend: 'The money', updates: [{ text: '12.50', currency: 'USD' }] })
  })

  it.each<[FieldTypeName, RawField, boolean]>([
    ['integer', { text: 'many', currency: '' }, true],
    ['integer', { text: '', currency: '' }, false],
    ['money', { text: '12', currency: '' }, true],
    ['money', { text: '12', currency: 'EUR' }, false],
  ])('marks an invalid %s value %o as invalid: %s', (type, raw, invalid) => {
    const wrapper = editor(field(type), raw)
    const control = wrapper.get('#f')
    expect({
      invalid: control.attributes('aria-invalid') === 'true',
      problem: wrapper.find('#f-problem').exists(),
    }).toEqual({ invalid, problem: invalid })
  })
})

describe('FieldList', () => {
  it('renders one editor per field and updates the field that changed', async () => {
    const entries = [field('text'), field('integer')]
    const wrapper = mount(FieldList, {
      props: {
        entries,
        idPrefix: 'copy',
        modelValue: { text: { text: 'a', currency: '' } },
      },
    })
    await wrapper.get('#copy-integer').setValue('3')
    expect({
      count: wrapper.findAll('[data-test="field"]').length,
      update: wrapper.emitted('update:modelValue')?.[0],
    }).toEqual({
      count: 2,
      update: [
        {
          text: { text: 'a', currency: '' },
          integer: { text: '3', currency: '' },
        },
      ],
    })
  })
})
