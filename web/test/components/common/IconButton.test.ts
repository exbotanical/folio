import { Copy, Download } from '@lucide/vue'
import { mount } from '@vue/test-utils'
import { describe, expect, it } from 'vitest'

import IconButton from '../../../src/components/common/IconButton.vue'

describe('IconButton', () => {
  it('names the button and shows the name as its tooltip', async () => {
    const wrapper = mount(IconButton, { props: { label: 'Copy path', icon: Copy } })
    await wrapper.get('button').trigger('click')
    expect({
      name: wrapper.get('button').attributes('aria-label'),
      tooltip: wrapper.get('.tooltip').text(),
      hidden: wrapper.get('.tooltip').attributes('aria-hidden'),
      icon: wrapper.get('svg').attributes('aria-hidden'),
      clicks: wrapper.emitted('click')?.length,
    }).toEqual({
      name: 'Copy path',
      tooltip: 'Copy path',
      hidden: 'true',
      icon: 'true',
      clicks: 1,
    })
  })

  it('renders a download link with its name', () => {
    const wrapper = mount(IconButton, {
      props: {
        label: 'Download File: EPUB',
        icon: Download,
        href: 'files/b7q2?download=1',
        download: true,
      },
    })
    const link = wrapper.get('a')
    expect([
      link.attributes('href'),
      link.attributes('download'),
      link.attributes('aria-label'),
    ]).toEqual(['files/b7q2?download=1', '', 'Download File: EPUB'])
  })

  it('disables a danger button', () => {
    const wrapper = mount(IconButton, {
      props: { label: 'Delete', icon: Copy, danger: true, disabled: true },
    })
    expect([
      wrapper.get('button').classes(),
      wrapper.get('button').attributes('disabled'),
    ]).toEqual([['icon-button', 'danger'], ''])
  })
})
