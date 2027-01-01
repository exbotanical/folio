import { mount } from '@vue/test-utils'
import { describe, expect, it } from 'vitest'

import CaptureApp from '../../src/capture/CaptureApp.vue'

describe('CaptureApp', () => {
  it('renders the page heading', () => {
    expect(mount(CaptureApp).get('h1').text()).toBe('folio capture')
  })
})
