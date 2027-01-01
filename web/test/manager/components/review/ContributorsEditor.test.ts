import { mount } from '@vue/test-utils'
import { describe, expect, it } from 'vitest'

import ContributorsEditor from '../../../../src/manager/components/review/ContributorsEditor.vue'

import type { ContributorDraft } from '../../../../src/api/generated/types.gen'
import type { Level } from '../../../../src/lib/catalogue/roles'

function editor(level: Level, modelValue: ContributorDraft[]) {
  return mount(ContributorsEditor, { props: { level, idPrefix: 'c', modelValue } })
}

function lastUpdate(wrapper: ReturnType<typeof editor>): unknown {
  return wrapper.emitted('update:modelValue')?.at(-1)?.[0]
}

describe('ContributorsEditor', () => {
  it('offers the roles of its level by label', () => {
    const labels = editor('work', [{ name: 'Spengler', role: 'aut' }])
      .findAll('#c-0-role option')
      .map(option => option.text())
    expect(labels).toEqual([
      'No role',
      'Author',
      'Attributed name',
      'Dubious author',
      'Compiler',
    ])
  })

  it('marks a role of the other level and keeps it selectable', () => {
    const wrapper = editor('work', [{ name: 'Atkinson', role: 'trl' }])
    const role = wrapper.get('#c-0-role')
    expect({
      invalid: role.attributes('aria-invalid'),
      selected: wrapper.get<HTMLSelectElement>('#c-0-role').element.value,
      problem: wrapper.find('#c-0-problem').exists(),
    }).toEqual({ invalid: 'true', selected: 'trl', problem: true })
  })

  it('edits the name, role, and authorized name of a contributor', async () => {
    const wrapper = editor('edition', [{ name: 'Atkinson', role: 'trl' }])
    await wrapper.get('#c-0-name').setValue('Atkinson, C. F.')
    await wrapper.setProps({ modelValue: [{ name: 'Atkinson, C. F.', role: 'trl' }] })
    await wrapper.get('#c-0-role').setValue('edt')
    await wrapper.setProps({ modelValue: [{ name: 'Atkinson, C. F.', role: 'edt' }] })
    await wrapper.get('#c-0-authorized').setValue('Atkinson, Charles Francis')
    expect(lastUpdate(wrapper)).toEqual([
      {
        name: 'Atkinson, C. F.',
        role: 'edt',
        authorized_name: 'Atkinson, Charles Francis',
      },
    ])
  })

  it('clears a role chosen as no role', async () => {
    const wrapper = editor('edition', [{ name: 'Atkinson', role: 'trl' }])
    await wrapper.get('#c-0-role').setValue('')
    expect(lastUpdate(wrapper)).toEqual([{ name: 'Atkinson', role: null }])
  })

  it('adds a contributor with the first role of its level and removes one', async () => {
    const wrapper = editor('edition', [{ name: 'Atkinson', role: 'trl' }])
    await wrapper.findAll('button').at(-1)?.trigger('click')
    const added = lastUpdate(wrapper)
    await wrapper.findAll('button.remove').at(-1)?.trigger('click')
    expect([added, lastUpdate(wrapper)]).toEqual([
      [
        { name: 'Atkinson', role: 'trl' },
        { name: '', role: 'edc' },
      ],
      [{ name: 'Atkinson', role: 'trl' }],
    ])
  })
})
