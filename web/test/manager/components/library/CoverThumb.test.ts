import { mount } from '@vue/test-utils'
import { describe, expect, it } from 'vitest'

import CoverThumb from '../../../../src/manager/components/library/CoverThumb.vue'

describe('CoverThumb', () => {
  it('shows the kept cover of the edition', () => {
    const wrapper = mount(CoverThumb, { props: { edition: 10, title: 'Edda' } })
    expect(wrapper.get('img').attributes('src')).toBe('/api/editions/10/cover')
  })

  it.each([
    ['no edition', null, 'Untergang des Abendlandes', 'UD'],
    ['no edition', undefined, '"Edda" 1', 'E'],
  ])('shows the initials of the title for %s', (_, edition, title, initials) => {
    const wrapper = mount(CoverThumb, { props: { edition, title } })
    expect([wrapper.find('img').exists(), wrapper.text()]).toEqual([false, initials])
  })

  it('shows the placeholder when the cover does not load, and tries a new edition', async () => {
    const wrapper = mount(CoverThumb, { props: { edition: 10, title: 'Iliad' } })
    await wrapper.get('img').trigger('error')
    const failed = wrapper.find('[data-test="cover-placeholder"]').exists()
    await wrapper.setProps({ edition: 11 })
    expect([failed, wrapper.get('img').attributes('src')]).toEqual([
      true,
      '/api/editions/11/cover',
    ])
  })
})
