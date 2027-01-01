import { mount } from '@vue/test-utils'
import { describe, expect, it } from 'vitest'

import ManagerApp from '../../src/manager/ManagerApp.vue'

describe('ManagerApp', () => {
  it('renders the page heading', () => {
    expect(mount(ManagerApp).get('h1').text()).toBe('folio')
  })
})
